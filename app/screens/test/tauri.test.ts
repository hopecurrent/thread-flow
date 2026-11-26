// SPDX-License-Identifier: LicenseRef-Proprietary
// The door over Tauri's commands, against fake calls: what each command is
// sent, and what the protocol hears back.
import assert from "node:assert/strict";
import { test } from "vitest";
import {
  DUMP_COMMAND,
  DUMPING_COMMAND,
  INTENT_COMMAND,
  VIEWS_COMMAND,
  dumper,
  inApp,
  overTauri,
  type Ipc,
} from "../src/tauri.ts";
import type { Listening } from "../src/transport.ts";

type Call = { command: string; args: Record<string, unknown> };

/** Fake calls that answer every command with `answer`, and keep each call and the last channel. */
function fake(answer: "ok" | "refused") {
  const calls: Call[] = [];
  const heard: { to: ((text: string) => void) | null } = { to: null };
  const ipc: Ipc = {
    invoke: (command, args) => {
      calls.push({ command, args });
      return answer === "ok" ? Promise.resolve(null) : Promise.reject(new Error("refused"));
    },
    channel: (to) => {
      heard.to = to;
      return "the-channel";
    },
  };
  return { ipc, calls, heard };
}

/** A listener that keeps what it hears, in order. */
function listener() {
  const told: string[] = [];
  const on: Listening = {
    opened: () => told.push("opened"),
    lost: () => told.push("lost"),
    view: (text) => told.push(`view ${text}`),
  };
  return { on, told };
}

const settle = async (): Promise<void> => {
  for (let turn = 0; turn < 5; turn += 1) await Promise.resolve();
};

test("the app's page is always admitted", async () => {
  const { ipc } = fake("ok");
  assert.equal(await overTauri(ipc).admit(), true);
});

test("an intent goes to the intent command as JSON, with its screen", async () => {
  const { ipc, calls } = fake("ok");
  await overTauri(ipc).post({ kind: "stop", card: 3 }, "page-7");
  assert.deepEqual(calls, [
    { command: INTENT_COMMAND, args: { intent: '{"kind":"stop","card":3}', screen: "page-7" } },
  ]);
});

test("an intent the shell takes is taken", async () => {
  const { ipc } = fake("ok");
  assert.equal(await overTauri(ipc).post({ kind: "stop", card: 3 }, "page-7"), true);
});

test("an intent the shell refuses is not taken", async () => {
  const { ipc } = fake("refused");
  assert.equal(await overTauri(ipc).post({ kind: "stop", card: 3 }, "page-7"), false);
});

test("the stream opens by the views command, with its screen and channel", () => {
  const { ipc, calls } = fake("ok");
  overTauri(ipc).listen("page-7", listener().on);
  assert.deepEqual(calls, [
    { command: VIEWS_COMMAND, args: { screen: "page-7", channel: "the-channel" } },
  ]);
});

test("a stream the shell opens is opened", async () => {
  const { ipc } = fake("ok");
  const { on, told } = listener();
  overTauri(ipc).listen("page-7", on);
  await settle();
  assert.deepEqual(told, ["opened"]);
});

test("a stream the shell refuses is lost", async () => {
  const { ipc } = fake("refused");
  const { on, told } = listener();
  overTauri(ipc).listen("page-7", on);
  await settle();
  assert.deepEqual(told, ["lost"]);
});

test("each message on the channel is a view", () => {
  const { ipc, heard } = fake("ok");
  const { on, told } = listener();
  overTauri(ipc).listen("page-7", on);
  heard.to?.('{"kind":"changed"}');
  assert.deepEqual(told, ['view {"kind":"changed"}']);
});

test("a page with Tauri's internals is in the app", () => {
  assert.equal(inApp({ __TAURI_INTERNALS__: {} }), true);
});

test("a page without them is in a browser", () => {
  assert.equal(inApp({}), false);
});

/** Fake calls where `dumping` answers `on`, keeping every call. */
function dumpingIs(on: unknown) {
  const calls: Call[] = [];
  const ipc: Ipc = {
    invoke: (command, args) => {
      calls.push({ command, args });
      return Promise.resolve(command === DUMPING_COMMAND ? on : null);
    },
    channel: () => "the-channel",
  };
  return { ipc, calls };
}

test("with dumping off there is no dumper", async () => {
  const { ipc } = dumpingIs(false);
  assert.equal(await dumper(ipc), null);
});

test("a shell that cannot say leaves dumping off", async () => {
  const { ipc } = fake("refused");
  assert.equal(await dumper(ipc), null);
});

test("with dumping on a dump goes to the dump command as it is", async () => {
  const { ipc, calls } = dumpingIs(true);
  const keep = await dumper(ipc);
  keep?.({ why: "draw", html: "<p></p>", view: '{"kind":"list"}' });
  assert.deepEqual(calls.at(-1), {
    command: DUMP_COMMAND,
    args: { why: "draw", html: "<p></p>", view: '{"kind":"list"}' },
  });
});
