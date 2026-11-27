// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { thread } from "../src/screens/thread.ts";
import { S, when } from "../src/strings.ts";
import { byTag, textOf } from "./tree.ts";
import { threadViewFixture } from "./views.ts";

const root = thread(threadViewFixture);
const sections = byTag(root, "section");

test("a thread names its subject and everyone in it", () => {
  assert.deepEqual(byTag(root, "h1").map(textOf), [threadViewFixture.subject]);
  const text = textOf(root);
  for (const one of threadViewFixture.participants) assert.ok(text.includes(one), text);
});

test("every message is a section, oldest first, with its sender and recipients", () => {
  assert.equal(sections.length, threadViewFixture.messages.length);
  threadViewFixture.messages.forEach((message, at) => {
    const text = textOf(sections[at]!);
    assert.ok(text.includes(message.from), text);
    for (const one of message.to) assert.ok(text.includes(one), text);
    assert.equal(byTag(sections[at]!, "time")[0]!.attrs.datetime, message.at);
    assert.ok(text.includes(when(message.at)), text);
  });
});

test("a message's body is text, and its attachments are named", () => {
  const last = sections[1]!;
  assert.ok(textOf(last).includes("the answer"), textOf(last));
  assert.ok(textOf(last).includes("plan.pdf"), textOf(last));
});

test("a message with no body says so", () => {
  const empty = thread({
    ...threadViewFixture,
    messages: [{ ...threadViewFixture.messages[0]!, body: "" }],
  });
  assert.ok(textOf(empty).includes(S.thread.noBody), textOf(empty));
  assert.equal(byTag(empty, "section").length, 1);
});
