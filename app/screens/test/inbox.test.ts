// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { inbox } from "../src/screens/inbox.ts";
import { count, S, when } from "../src/strings.ts";
import { byTag, textOf } from "./tree.ts";
import { inboxViewFixture } from "./views.ts";

const root = inbox(inboxViewFixture);

test("the inbox has its heading", () => {
  assert.deepEqual(byTag(root, "h1").map(textOf), [S.inbox.heading]);
});

test("every thread is a row, in the core's order, linking to it", () => {
  const rows = byTag(root, "li");
  assert.equal(rows.length, inboxViewFixture.threads.length);
  assert.deepEqual(
    byTag(root, "a").map((link) => link.attrs.href),
    inboxViewFixture.threads.map((one) => `#thread/${one.account}/${one.id}`),
  );
});

test("a row shows its subject, everyone in it, its mailbox, how many messages, and when", () => {
  const rows = byTag(root, "li");
  inboxViewFixture.threads.forEach((thread, at) => {
    const text = textOf(rows[at]!);
    assert.ok(text.includes(thread.subject), text);
    for (const one of thread.participants) assert.ok(text.includes(one), text);
    assert.ok(text.includes("Work"), text);
    assert.ok(text.includes(count(S.inbox.messages, thread.messages)), text);
    assert.ok(text.includes(when(thread.at)), text);
  });
});

test("with no mailbox, the inbox says how to add one", () => {
  const empty = inbox({ ...inboxViewFixture, mailboxes: [], threads: [] });
  assert.ok(textOf(empty).includes(S.inbox.noMailbox), textOf(empty));
  assert.equal(byTag(empty, "li").length, 0);
});

test("with a mailbox and no thread, the inbox says it is empty", () => {
  const empty = inbox({ ...inboxViewFixture, threads: [] });
  assert.ok(textOf(empty).includes(S.inbox.empty), textOf(empty));
  assert.equal(byTag(empty, "li").length, 0);
});
