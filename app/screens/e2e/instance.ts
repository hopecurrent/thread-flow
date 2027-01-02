// SPDX-License-Identifier: LicenseRef-Proprietary
// One real instance for the browser tests: the hub the person runs, with the
// token it made, the screens it built, and the folder it was given. The tests
// use the token the hub wrote, not one they chose, so they walk the same path
// a person walks.
import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { freePort } from "../test/hub.ts";

const ROOT = join(import.meta.dirname, "../../..");
const HUB = join(process.env.CARGO_TARGET_DIR ?? join(ROOT, "target"), "debug/thread-flow-hub");
const SCREENS = join(import.meta.dirname, "../dist");

/** One hub the browser can open, and the token it made. */
export type Instance = {
  readonly child: ChildProcess;
  readonly base: string;
  readonly token: string;
  readonly data: string;
  stop(): Promise<void>;
};

/** Builds the screens the hub serves, so the bundle matches the source. */
export function buildScreens(): void {
  execFileSync("npm", ["run", "build", "-w", "screens"], {
    cwd: join(ROOT, "app"),
    stdio: "ignore",
  });
}

/** Waits until `path` holds something, and gives it. */
function readWhenThere(path: string, until: number): string {
  try {
    const text = readFileSync(path, "utf8").trim();
    if (text !== "") return text;
  } catch {
    // The hub has not written it yet.
  }
  if (Date.now() > until) throw new Error(`the hub never wrote ${path}`);
  return "";
}

/** Waits until the hub answers a session with the token it made. */
async function listening(base: string, token: string): Promise<void> {
  const until = Date.now() + 20_000;
  for (;;) {
    try {
      const answer = await fetch(`${base}/session`, {
        method: "POST",
        headers: { "x-token": token },
        body: "",
      });
      if (answer.status === 204) return;
    } catch {
      // The hub is not up yet.
    }
    if (Date.now() > until) throw new Error("the hub never answered");
    await new Promise((done) => setTimeout(done, 100));
  }
}

/** Starts one hub over `data`, or a fresh folder when none is given. */
export async function start(data?: string): Promise<Instance> {
  const folder = data ?? join(mkdtempSync(join(tmpdir(), "thread-flow-page-")), "data");
  mkdirSync(folder, { recursive: true });
  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  // A token left from an earlier run would be read before this hub wrote its
  // own; the test wants the token of the run that is up.
  rmSync(join(folder, "protocol.token"), { force: true });
  const env = { ...process.env };
  delete env.THREAD_FLOW_TOKEN; // The hub makes its own, as it does for a person.
  // The design-loop weave's place: a fixture in the tree, not the tree's own
  // `weaves/` (`WEAVE-builtin`).
  env.THREAD_FLOW_DESIGN_LOOP = join(ROOT, "crates/server/tests/fixtures/design-loop");
  const child = spawn(
    HUB,
    [
      "--data",
      folder,
      "--folder",
      join(folder, "..", "work"),
      "--port",
      String(port),
      "--screens",
      SCREENS,
      "--log",
      "info",
    ],
    { env, stdio: "ignore" },
  );
  const tokenPath = join(folder, "protocol.token");
  let token = "";
  for (const until = Date.now() + 20_000; token === "";) {
    token = readWhenThere(tokenPath, until);
    if (token === "") await new Promise((done) => setTimeout(done, 50));
  }
  await listening(base, token);

  return {
    child,
    base,
    token,
    data: folder,
    stop: async () => {
      if (child.exitCode !== null) return;
      child.kill("SIGKILL");
      await new Promise((done) => {
        child.once("exit", () => done(null));
        setTimeout(done, 2000, null);
      });
    },
  };
}

/** Writes a Maildir message, for a test that needs one. */
export function writeMessage(path: string, headers: string[], body: string): void {
  mkdirSync(join(path, "cur"), { recursive: true });
  writeFileSync(
    join(path, "cur", String(Date.now()) + String(Math.random()).slice(2)),
    [...headers, "", body, ""].join("\n"),
  );
}
