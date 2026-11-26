// SPDX-License-Identifier: LicenseRef-Proprietary
// The protocol against a fake page, a fake fetch and a fake EventSource. The
// fake core answers the session's post and the intents' posts apart, so a test
// can shut the door and still see what the page tries.
import assert from "node:assert/strict";
import { test } from "vitest";
import type { View } from "../../generated/View.ts";
import type { VNode } from "../src/h.ts";
import { S } from "../src/strings.ts";
import { overHttp, type Post, type Source } from "../src/http.ts";
import { start, type Screen, type World } from "../src/transport.ts";
import { textOf } from "./tree.ts";
import { cardPerson, helpModel, listEmpty, newModel, statusAll } from "./views.ts";

type Listener = (event: MessageEvent<string>) => void;

class FakeSource implements Source {
  static opened: FakeSource[] = [];
  readonly listeners = new Map<string, Listener[]>();
  readonly url: string;
  constructor(url: string) {
    this.url = url;
    FakeSource.opened.push(this);
  }
  addEventListener(type: string, listener: Listener): void {
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), listener]);
  }
  fire(type: string, data = ""): void {
    for (const listener of this.listeners.get(type) ?? []) {
      listener({ data } as MessageEvent<string>);
    }
  }
}

type Posted = { url: string; init: Post };
type Answer = number | Error;

type Setup = {
  /** The page's fragment. */
  fragment?: string;
  /** The core's origin, as the page sees it. */
  core?: string;
  /** The token the page was handed. */
  token?: string | null;
  /** How the core answers the session's post. */
  session?: Answer;
  /** How the core answers an intent's post. */
  intent?: Answer;
};

const answerWith = (answer: Answer): Promise<{ status: number }> =>
  typeof answer === "number" ? Promise.resolve({ status: answer }) : Promise.reject(answer);

/** Lets every promise under way finish: awaited promises only, no timer. */
async function settle(): Promise<void> {
  for (let turn = 0; turn < 20; turn += 1) await Promise.resolve();
}

/** A page whose protocol has started and whose session's post has been answered. */
async function page(setup: Setup = {}) {
  const { fragment = "#list", core = "", token = null, session = 204, intent = 202 } = setup;
  FakeSource.opened = [];
  const seen = {
    /** Every post, in order. */
    all: [] as Posted[],
    /** The session's posts. */
    sessions: [] as Posted[],
    /** The intents' posts. */
    posted: [] as Posted[],
    drawn: [] as Screen[],
    alerts: [] as (string | null)[],
    fragment,
    went: [] as string[],
  };
  const world: World = {
    screen: "page-7",
    carrier: overHttp({
      core,
      token,
      fetch: (url, init) => {
        const isSession = url.endsWith("/session");
        seen.all.push({ url, init });
        (isSession ? seen.sessions : seen.posted).push({ url, init });
        return answerWith(isSession ? session : intent);
      },
      EventSource: FakeSource,
    }),
    fragment: () => seen.fragment,
    go: (to) => {
      seen.went.push(to);
      seen.fragment = to;
    },
    draw: (view) => seen.drawn.push(view),
    alert: (node: VNode | null) => seen.alerts.push(node && textOf(node)),
  };
  const protocol = start(world);
  const streamsAtStart = FakeSource.opened.length;
  await settle();
  const fire = (type: string, data = ""): void => {
    const source = FakeSource.opened[0];
    assert.ok(source, "no stream is open");
    source.fire(type, data);
  };
  const receive = (view: View) => fire("message", JSON.stringify(view));
  const bodies = () => seen.posted.map((p) => JSON.parse(p.init.body) as unknown);
  return { seen, protocol, fire, receive, bodies, streamsAtStart };
}

const urls = () => FakeSource.opened.map((source) => source.url);

// The door

test("the session is asked for first, by an empty POST to /session", async () => {
  const { seen, fire } = await page();
  fire("open");
  await settle();
  assert.deepEqual(seen.all[0], {
    url: "/session",
    init: { method: "POST", headers: {}, body: "" },
  });
  assert.equal(seen.sessions.length, 1);
  assert.equal(seen.all[1]?.url, "/intent");
});

test("no stream is open before the core has answered the session", async () => {
  const { streamsAtStart } = await page();
  assert.equal(streamsAtStart, 0);
});

test("a page that was handed a token shows it in the X-Token header", async () => {
  const { seen } = await page({ token: "t0ken" });
  assert.deepEqual(seen.sessions[0]?.init.headers, { "X-Token": "t0ken" });
});

test("a page that was handed no token asks for its session with no token header", async () => {
  const { seen } = await page({ token: null });
  assert.deepEqual(seen.sessions[0]?.init.headers, {});
});

test("the session is asked for at the core's address when the core did not serve the page", async () => {
  const { seen } = await page({ core: "http://127.0.0.1:1421" });
  assert.equal(seen.sessions[0]?.url, "http://127.0.0.1:1421/session");
});

test("a session made with 204 opens the stream once, at the core's /views, named by the screen", async () => {
  const { seen } = await page();
  assert.deepEqual(urls(), ["/views?screen=page-7"]);
  assert.deepEqual(seen.alerts, []);
});

test("a page the core did not serve opens the stream at the core's address", async () => {
  await page({ core: "http://127.0.0.1:1421" });
  assert.deepEqual(urls(), ["http://127.0.0.1:1421/views?screen=page-7"]);
});

test("the token never rides on the stream's address", async () => {
  await page({ token: "t0ken" });
  assert.ok(!urls()[0]!.includes("t0ken"));
});

test("a session refused with 401 shows the locked words, opens no stream and asks for no screen", async () => {
  const { seen } = await page({ session: 401 });
  assert.deepEqual(seen.alerts, [S.failed.locked]);
  assert.deepEqual(urls(), []);
  assert.deepEqual(seen.posted, []);
  assert.deepEqual(seen.drawn, []);
});

test("any answer to the session but 204 is locked", async () => {
  for (const status of [200, 202, 400, 403, 404, 500, 503]) {
    const { seen } = await page({ session: status, token: "t0ken" });
    assert.deepEqual(seen.alerts, [S.failed.locked], String(status));
    assert.deepEqual(urls(), [], String(status));
    assert.deepEqual(seen.posted, [], String(status));
  }
});

test("a session fetch that throws shows the not-answering words and opens no stream", async () => {
  const { seen } = await page({ session: new TypeError("network") });
  assert.deepEqual(seen.alerts, [S.failed.lost]);
  assert.deepEqual(urls(), []);
  assert.deepEqual(seen.posted, []);
});

test("the session is asked for once, however often the stream opens again", async () => {
  const { seen, fire } = await page();
  fire("open");
  fire("error");
  fire("open");
  await settle();
  assert.equal(seen.sessions.length, 1);
  assert.equal(FakeSource.opened.length, 1);
});

// Intents

test("an intent is posted as JSON to /intent, named by the screen", async () => {
  const { protocol, seen } = await page();
  await protocol.send({ kind: "move", card: 5, action: "accept" });
  assert.deepEqual(seen.posted, [
    {
      url: "/intent",
      init: {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-Thread-Flow-Screen": "page-7" },
        body: '{"kind":"move","card":5,"action":"accept"}',
      },
    },
  ]);
});

test("an intent carries no token header, and the token nowhere", async () => {
  const { protocol, fire, seen } = await page({ token: "t0ken" });
  fire("open");
  await protocol.send({ kind: "stop", card: 5 });
  await settle();
  assert.equal(seen.posted.length, 2);
  for (const post of seen.posted) {
    assert.deepEqual(Object.keys(post.init.headers), ["Content-Type", "X-Thread-Flow-Screen"]);
    assert.ok(!JSON.stringify(post).includes("t0ken"));
  }
});

test("an intent goes to the core's address when the core did not serve the page", async () => {
  const { protocol, seen } = await page({ core: "http://127.0.0.1:1421" });
  await protocol.send({ kind: "stop", card: 5 });
  assert.equal(seen.posted[0]!.url, "http://127.0.0.1:1421/intent");
});

test("an intent the core takes with 202 raises no alert", async () => {
  const { protocol, seen } = await page();
  await protocol.send({ kind: "show", view: { kind: "list" } });
  assert.deepEqual(seen.alerts, []);
});

test("an answer other than 202 is reported as not taken", async () => {
  for (const status of [200, 204, 400, 401, 413, 503]) {
    const { protocol, seen } = await page({ intent: status });
    await protocol.send({ kind: "stop", card: 5 });
    assert.equal(seen.alerts.at(-1), S.failed["not-taken"], String(status));
  }
});

test("a fetch that throws is reported as the core not answering", async () => {
  const { protocol, seen } = await page({ intent: new TypeError("network") });
  await protocol.send({ kind: "stop", card: 5 });
  assert.equal(seen.alerts.at(-1), S.failed.lost);
});

// The stream

test("when the stream opens, the screen of the current fragment is asked for", async () => {
  const { fire, bodies } = await page({ fragment: "#card/8" });
  fire("open");
  await settle();
  assert.deepEqual(bodies(), [{ kind: "show", view: { kind: "card", number: 8 } }]);
});

test("every time the stream opens again, the screen is asked for again", async () => {
  const { fire, bodies, seen } = await page({ fragment: "#help" });
  fire("open");
  seen.fragment = "#new";
  fire("open");
  await settle();
  assert.deepEqual(bodies(), [
    { kind: "show", view: { kind: "help" } },
    { kind: "show", view: { kind: "new" } },
  ]);
});

test("an empty fragment asks for the home screen", async () => {
  const { fire, bodies } = await page({ fragment: "" });
  fire("open");
  await settle();
  assert.deepEqual(bodies(), [{ kind: "show", view: { kind: "home" } }]);
});

test("when the stream opens, an alert that stood is cleared", async () => {
  const { fire, seen } = await page();
  fire("error");
  fire("open");
  assert.deepEqual(seen.alerts.slice(0, 2), [S.failed.lost, null]);
});

test("an error on the stream is reported as the core not answering, and the stream is kept", async () => {
  const { fire, seen } = await page();
  fire("error");
  await settle();
  assert.deepEqual(seen.alerts, [S.failed.lost]);
  assert.equal(FakeSource.opened.length, 1);
});

// Views

test("a screen's view is drawn", async () => {
  const { receive, seen } = await page({ fragment: "#list" });
  receive(listEmpty);
  assert.deepEqual(seen.drawn, [listEmpty]);
});

test("every screen's view is drawn on its own fragment", async () => {
  const each: [string, Screen][] = [
    ["#list", listEmpty],
    ["#status", statusAll],
    ["#new", newModel],
    ["#help", helpModel],
  ];
  for (const [fragment, view] of each) {
    const { receive, seen } = await page({ fragment });
    receive(view);
    assert.deepEqual(seen.drawn, [view], fragment);
  }
});

test("a view that is not JSON is told as a failed screen, with what the browser said", async () => {
  const { fire, seen } = await page();
  fire("message", "{not json");
  assert.deepEqual(seen.drawn, []);
  assert.equal(seen.alerts.length, 1);
  const told = seen.alerts[0] ?? "";
  assert.ok(told.startsWith(S.failed.broke), told);
  assert.ok(told.length > S.failed.broke.length, "the browser's words follow");
});

test("a view of a kind this page does not know is told as a failed screen, by its kind", async () => {
  const { fire, seen } = await page();
  fire("message", JSON.stringify({ kind: "from-a-newer-core" }));
  assert.deepEqual(seen.drawn, []);
  assert.deepEqual(seen.alerts, [`${S.failed.broke}${S.failed.more}from-a-newer-core`]);
});

test("a screen that throws while it is drawn is told as a failed screen", async () => {
  FakeSource.opened = [];
  const alerts: (string | null)[] = [];
  start({
    screen: "page-7",
    carrier: overHttp({
      core: "",
      token: null,
      fetch: () => Promise.resolve({ status: 204 }),
      EventSource: FakeSource,
    }),
    fragment: () => "#list",
    go: () => {},
    draw: () => {
      throw new Error("the row has no card");
    },
    alert: (node) => alerts.push(node && textOf(node)),
  });
  await settle();
  FakeSource.opened[0]?.fire("message", JSON.stringify(listEmpty));
  assert.deepEqual(alerts, [`${S.failed.broke}${S.failed.more}the row has no card`]);
});

test("a view that is read and drawn raises no alert", async () => {
  const { receive, seen } = await page({ fragment: "#list" });
  receive(listEmpty);
  assert.deepEqual(seen.alerts, []);
});

test("a card's view is drawn on that card's fragment", async () => {
  const { receive, seen } = await page({ fragment: "#card/8" });
  receive(cardPerson);
  assert.deepEqual(seen.drawn, [cardPerson]);
});

test("a view that arrives late for another screen is not drawn", async () => {
  const { receive, seen } = await page({ fragment: "#card/9" });
  receive(cardPerson);
  receive(newModel);
  receive(listEmpty);
  assert.deepEqual(seen.drawn, []);
});

test("changed asks for the current screen again", async () => {
  const { receive, bodies, seen } = await page({ fragment: "#new" });
  receive({ kind: "changed" });
  await settle();
  assert.deepEqual(bodies(), [{ kind: "show", view: { kind: "new" } }]);
  assert.deepEqual(seen.drawn, []);
});

test("go changes the fragment to the view it names", async () => {
  const { receive, seen } = await page({ fragment: "#new" });
  receive({ kind: "go", view: { kind: "card", number: 17 } });
  await settle();
  assert.deepEqual(seen.went, ["#card/17"]);
  assert.deepEqual(seen.posted, []);
});

test("go to the screen already in view asks for it again, since the fragment will not change", async () => {
  const { receive, seen, bodies } = await page({ fragment: "" });
  receive({ kind: "go", view: { kind: "home" } });
  await settle();
  assert.deepEqual(seen.went, []);
  assert.deepEqual(bodies(), [{ kind: "show", view: { kind: "home" } }]);
});

test("failed is reported in the catalog's words for its error, then the core's reason, and nothing is drawn", async () => {
  const { receive, seen } = await page({ fragment: "#card/8" });
  receive({ kind: "failed", error: "refused", text: "card 8 is accepted" });
  await settle();
  assert.deepEqual(seen.alerts, [`${S.failed.refused}${S.failed.more}card 8 is accepted`]);
  assert.deepEqual(seen.drawn, []);
  assert.deepEqual(seen.posted, []);
});

// The alert

test("sending an intent that writes clears the alert of the one before", async () => {
  const { protocol, receive, seen } = await page({ fragment: "#card/8" });
  receive({ kind: "failed", error: "refused", text: "" });
  await protocol.send({ kind: "move", card: 8, action: "release" });
  assert.deepEqual(seen.alerts, [S.failed.refused, null]);
});

test("asking for a screen again leaves a standing alert", async () => {
  const { receive, seen } = await page({ fragment: "#card/8" });
  receive({ kind: "failed", error: "refused", text: "" });
  receive({ kind: "changed" });
  await settle();
  assert.deepEqual(seen.alerts, [S.failed.refused]);
});

test("moving to another fragment clears the alert and asks for its screen", async () => {
  const { protocol, seen, bodies } = await page({ fragment: "#list" });
  seen.fragment = "#help";
  await protocol.moved();
  assert.deepEqual(seen.alerts, [null]);
  assert.deepEqual(bodies(), [{ kind: "show", view: { kind: "help" } }]);
});
