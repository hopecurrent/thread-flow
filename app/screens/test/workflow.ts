// SPDX-License-Identifier: LicenseRef-Proprietary
// A workflow test: the real hub, the real screens, and a real DOM. The hub
// runs as the program's own binary; each view it sends is drawn by the same
// screen the person sees, into a page happy-dom builds. The test then finds
// a control by its role and name, presses it, and the intent goes to the
// hub as it would from a browser. Nothing is drawn on a screen.
import { spawn, type ChildProcess } from "node:child_process";
import { mkdirSync, mkdtempSync } from "node:fs";
import { createServer, type Server } from "node:http";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Window } from "happy-dom";
import type { Intent } from "../../generated/Intent.ts";
import { draw } from "../src/draw.ts";
import { mount } from "../src/h.ts";
import { overHttp } from "../src/http.ts";
import { nav } from "../src/screens/nav.ts";
import { rail } from "../src/screens/rail.ts";
import type { Send } from "../src/screens/send.ts";
import { toRef } from "../src/route.ts";
import { start, type Protocol, type Screen } from "../src/transport.ts";
import { freePort } from "./hub.ts";

/** The token the hub and the page share. */
const TOKEN = "a-workflow-token-0123456789abcdef";

/** The hub's binary, built by `cargo xtask check`, in this run's target folder. */
export const HUB = join(
  process.env.CARGO_TARGET_DIR ?? join(import.meta.dirname, "../../../target"),
  "debug/thread-flow-hub",
);

/** What a workflow needs to start. */
export type Options = {
  /** The recorded model replies, in order; none runs no model. */
  readonly replies?: readonly string[];
  /** Sets up the scratch folder before the hub starts: a Maildir, a file. */
  readonly prepare?: (scratch: string) => void;
};

/** One page driven by the test. */
export type Workflow = {
  /** The page's document. */
  readonly document: Document;
  /** The region the screen is drawn in. */
  readonly main: HTMLElement;
  /** The alert's text, or empty. */
  readonly alert: string;
  /** The view drawn last. */
  view(): Screen;
  /** The fragment the page is on. */
  at(): string;
  /** The intents the page posted, in order. */
  posted(): readonly Intent[];
  /** Moves to a fragment and waits for the view it draws. */
  go(fragment: string): Promise<Screen>;
  /** Waits for the next view drawn. */
  next(): Promise<Screen>;
  /** Waits for the next view drawn that matches, letting the ones before it go. */
  until(matches: (view: Screen) => boolean): Promise<Screen>;
  /** How many times the program warmed the model (`DOOR-warm`); none without one. */
  warmed(): number;
  /** The hub's log, for a failure's message. */
  log(): string;
  /** Stops the hub and closes the page. */
  close(): Promise<void>;
};

/** The part of an EventSource the protocol uses. */
type Listener = (event: MessageEvent<string>) => void;

/** A view the test is waiting for. */
type Waiter = {
  resolve: (view: Screen) => void;
  timer: ReturnType<typeof setTimeout>;
};

/** A stream of server-sent events over fetch, so the token rides in a header. */
class Stream {
  readonly #listeners = new Map<string, Listener[]>();
  readonly #abort = new AbortController();

  constructor(url: string, token: string) {
    void this.#read(url, token);
  }

  addEventListener(type: string, listener: Listener): void {
    const all = this.#listeners.get(type) ?? [];
    all.push(listener);
    this.#listeners.set(type, all);
  }

  close(): void {
    this.#abort.abort();
  }

  #emit(type: string, data = ""): void {
    for (const listener of this.#listeners.get(type) ?? []) {
      listener({ data } as MessageEvent<string>);
    }
  }

  async #read(url: string, token: string): Promise<void> {
    try {
      const answer = await fetch(url, {
        headers: { "x-token": token },
        signal: this.#abort.signal,
      });
      if (!answer.ok || !answer.body) {
        this.#emit("error");
        return;
      }
      this.#emit("open");
      const reader = answer.body.getReader();
      const decoder = new TextDecoder();
      let rest = "";
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        rest = (rest + decoder.decode(value, { stream: true })).replaceAll("\r\n", "\n");
        let at = rest.indexOf("\n\n");
        while (at >= 0) {
          const block = rest.slice(0, at);
          rest = rest.slice(at + 2);
          const data = block
            .split("\n")
            .filter((line) => line.startsWith("data:"))
            .map((line) => line.slice(5).trimStart())
            .join("\n");
          if (data !== "") this.#emit("message", data);
          at = rest.indexOf("\n\n");
        }
      }
      this.#emit("error");
    } catch {
      this.#emit("error");
    }
  }
}

/** Waits until the hub listens on its port. */
function listening(port: number, until: number): Promise<void> {
  return new Promise((resolve, reject) => {
    const attempt = (): void => {
      const socket = connect(port, "127.0.0.1");
      socket.once("connect", () => {
        socket.destroy();
        resolve();
      });
      socket.once("error", () => {
        socket.destroy();
        if (Date.now() > until) reject(new Error(`the hub never listened on ${port}`));
        else setTimeout(attempt, 50);
      });
    };
    attempt();
  });
}

/** The stand-in for the model's host, and how many times the program warmed it. */
type Replay = { port: number; warmed(): number; close(): Promise<void> };

/** A chat request as the stand-in reads it. */
type Asked = { max_tokens?: unknown; tools?: unknown; stream?: unknown };

/**
 * Whether `asked` is the program's warm-up of a model on the device: one
 * token back and no tools (`DOOR-warm`).
 */
function isWarmUp(asked: Asked): boolean {
  return asked.max_tokens === 1 && (!Array.isArray(asked.tools) || asked.tools.length === 0);
}

/**
 * The recorded `reply` as a host that streams sends it when asked to
 * (`INF-stream`): one piece with the words or the tool calls and how it
 * ended, one with the usage, and the end.
 */
function streamed(reply: string): string {
  const whole = JSON.parse(reply) as {
    id: unknown;
    model: unknown;
    choices: { message: { content?: unknown; tool_calls?: unknown }; finish_reason: unknown }[];
  };
  const [choice] = whole.choices;
  const delta: Record<string, unknown> = { role: "assistant" };
  if (typeof choice?.message.content === "string") delta.content = choice.message.content;
  if (Array.isArray(choice?.message.tool_calls)) {
    delta.tool_calls = (choice.message.tool_calls as Record<string, unknown>[]).map(
      (call, index) => ({ ...call, index }),
    );
  }
  const words = {
    id: whole.id,
    object: "chat.completion.chunk",
    model: whole.model,
    choices: [{ index: 0, delta, finish_reason: choice?.finish_reason }],
  };
  const usage = { ...whole, object: "chat.completion.chunk", choices: [] };
  return `data: ${JSON.stringify(words)}\n\ndata: ${JSON.stringify(usage)}\n\ndata: [DONE]\n\n`;
}

/**
 * A server that answers each chat request of a run with the next recorded
 * reply, streamed when the request asks for a stream. The program's warm-up
 * is no request of a run: it takes none of the recorded replies.
 */
function replay(replies: readonly string[]): Promise<Replay> {
  const queue = [...replies];
  let warmed = 0;
  const server: Server = createServer((request, response) => {
    const chunks: Buffer[] = [];
    request.on("data", (chunk: Buffer) => chunks.push(chunk));
    request.on("end", () => {
      let asked: Asked = {};
      try {
        asked = JSON.parse(Buffer.concat(chunks).toString()) as Asked;
      } catch {
        // Not JSON: answered as any request of a run.
      }
      if (isWarmUp(asked)) {
        warmed += 1;
        response.writeHead(200, { "content-type": "application/json" });
        response.end(text("hi"));
        return;
      }
      const body = queue.shift();
      if (body === undefined) {
        response.writeHead(500, { "content-type": "application/json" });
        response.end(JSON.stringify({ error: { message: "the recording ran out" } }));
        return;
      }
      if (asked.stream === true) {
        response.writeHead(200, { "content-type": "text/event-stream" });
        response.end(streamed(body));
        return;
      }
      response.writeHead(200, { "content-type": "application/json" });
      response.end(body);
    });
  });
  return new Promise((resolve, reject) => {
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address !== null ? address.port : 0;
      resolve({
        port,
        warmed: () => warmed,
        close: () =>
          new Promise((done) => {
            server.close(() => done());
          }),
      });
    });
  });
}

/** The hub, killed when the workflow ends however it ends. */
class Hub {
  readonly #child: ChildProcess;
  readonly #log: string[] = [];

  constructor(child: ChildProcess) {
    this.#child = child;
    this.#child.stderr?.on("data", (chunk: Buffer) => this.#log.push(chunk.toString()));
  }

  log(): string {
    return this.#log.join("");
  }

  async stop(): Promise<void> {
    if (this.#child.exitCode !== null) return;
    this.#child.kill("SIGKILL");
    await new Promise((done) => {
      this.#child.once("exit", () => done(null));
      setTimeout(done, 2000, null);
    });
  }
}

/** Opens a workflow: the hub, its replay, and the page that drives it. */
export async function workflow(options: Options = {}): Promise<Workflow> {
  const scratch = mkdtempSync(join(tmpdir(), "thread-flow-workflow-"));
  const data = join(scratch, "data");
  const folder = join(scratch, "work");
  mkdirSync(data, { recursive: true });
  mkdirSync(folder, { recursive: true });
  options.prepare?.(scratch);

  const model = options.replies === undefined ? null : await replay(options.replies);
  const port = await freePort();
  const args = ["--data", data, "--folder", folder, "--port", String(port), "--log", "verbose"];
  if (model !== null) args.push("--model", "llamacpp/replay");
  const env = {
    ...process.env,
    THREAD_FLOW_TOKEN: TOKEN,
    ...(model === null
      ? {}
      : {
          LLAMACPP_API_BASE_URL: `http://127.0.0.1:${model.port}/v1`,
          LLAMACPP_API_KEY: "a-replay-key",
        }),
  };
  const child = spawn(HUB, args, { env, stdio: ["ignore", "ignore", "pipe"] });
  const hub = new Hub(child);
  await listening(port, Date.now() + 20_000);

  const window = new Window();
  const document = window.document as unknown as Document;
  const navRegion = document.createElement("nav");
  const alertRegion = document.createElement("div");
  const railRegion = document.createElement("div");
  const mainRegion = document.createElement("main");
  document.body.append(navRegion, alertRegion, railRegion, mainRegion);

  // A browser follows a link into the page's own fragment; so does the page.
  document.addEventListener("click", (event) => {
    const target = event.target as { closest?: (selector: string) => Element | null } | null;
    const anchor = target?.closest?.("a[href]") ?? null;
    const href = anchor?.getAttribute("href") ?? null;
    if (href === null || !href.startsWith("#")) return;
    event.preventDefault();
    move(href);
  });

  const base = overHttp({
    core: `http://127.0.0.1:${port}`,
    token: TOKEN,
    fetch: (url, init) => {
      // A Headers object replaces the token's header whatever its case, so
      // the core reads one value, not two joined by a comma.
      const headers = new Headers(init.headers);
      headers.set("x-token", TOKEN);
      return fetch(url, { ...init, headers });
    },
    EventSource: class extends Stream {
      constructor(url: string) {
        super(url, TOKEN);
      }
    },
  });

  const posted: Intent[] = [];
  const views: Screen[] = [];
  const waiting: Waiter[] = [];
  let protocol: Protocol | null = null;
  let fragment = "#home";
  let last: Screen | null = null;

  const send: Send = (intent) => {
    void protocol?.send(intent);
  };

  const arrived = (view: Screen): void => {
    last = view;
    const waitingOne = waiting.shift();
    if (waitingOne === undefined) {
      views.push(view);
      return;
    }
    clearTimeout(waitingOne.timer);
    waitingOne.resolve(view);
  };

  const next = (): Promise<Screen> => {
    const already = views.shift();
    if (already !== undefined) return Promise.resolve(already);
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        const at = waiting.findIndex((one) => one.timer === timer);
        if (at >= 0) waiting.splice(at, 1);
        reject(
          new Error(
            `no view came within 20s; the alert said ${JSON.stringify(alertRegion.textContent)}; the hub said:\n${hub.log()}`,
          ),
        );
      }, 20_000);
      waiting.push({ resolve, timer });
    });
  };

  const move = (to: string): void => {
    fragment = to;
    mount(nav(toRef(fragment)), navRegion, document);
    views.length = 0;
    queueMicrotask(() => {
      void protocol?.moved();
    });
  };

  protocol = start({
    screen: "workflow",
    carrier: {
      admit: () => base.admit(),
      post: async (intent, screen) => {
        posted.push(intent);
        return base.post(intent, screen);
      },
      listen: (screen, on) => base.listen(screen, on),
    },
    fragment: () => fragment,
    go: move,
    draw: (view) => {
      if ("attention" in view) mount(rail(view.attention), railRegion, document);
      else railRegion.replaceChildren();
      mount(draw(view, send, fragment), mainRegion, document);
      arrived(view);
    },
    alert: (node) => {
      if (node) mount(node, alertRegion, document);
      else alertRegion.replaceChildren();
    },
  });

  // The stream opens and the page asks for its first screen; wait for it.
  await next();

  return {
    document,
    main: mainRegion,
    get alert() {
      return alertRegion.textContent ?? "";
    },
    view: () => {
      if (last === null) throw new Error("no view was drawn");
      return last;
    },
    at: () => fragment,
    posted: () => posted,
    go: async (to) => {
      move(to);
      return next();
    },
    next,
    until: async (matches) => {
      for (;;) {
        const view = await next();
        if (matches(view)) return view;
      }
    },
    warmed: () => model?.warmed() ?? 0,
    log: () => hub.log(),
    close: async () => {
      await hub.stop();
      if (model !== null) await model.close();
    },
  };
}

/** One recorded reply: the assistant's message, as the provider wire carries it. */
export function reply(
  message: Readonly<Record<string, unknown>>,
  finish: "stop" | "tool_calls",
): string {
  return JSON.stringify({
    id: "chatcmpl-0",
    object: "chat.completion",
    created: 1,
    model: "replay",
    choices: [{ index: 0, message, finish_reason: finish }],
    provider: "DeepSeek",
    service_tier: "standard",
    usage: {
      prompt_tokens: 120,
      completion_tokens: 30,
      total_tokens: 150,
      cost: 0.000_042,
      prompt_tokens_details: { cached_tokens: 100 },
      completion_tokens_details: { reasoning_tokens: 10 },
    },
  });
}

/** A tool call the model makes. */
export function tool(name: string, args: Readonly<Record<string, unknown>>): string {
  return reply(
    {
      role: "assistant",
      content: null,
      tool_calls: [
        {
          id: "call-0",
          type: "function",
          function: { name, arguments: JSON.stringify(args) },
        },
      ],
    },
    "tool_calls",
  );
}

/** What the model says when it has nothing more to do. */
export function text(said: string): string {
  return reply({ role: "assistant", content: said }, "stop");
}
