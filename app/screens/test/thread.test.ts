// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import type { VNode } from "../src/h.ts";
import { thread } from "../src/screens/thread.ts";
import { S, when } from "../src/strings.ts";
import { byTag, fieldsOf, happening, nameOf, recorder, REQUEST, textOf } from "./tree.ts";
import { threadViewFixture } from "./views.ts";

const root = thread(threadViewFixture, () => {}, REQUEST);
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
  const empty = thread(
    { ...threadViewFixture, messages: [{ ...threadViewFixture.messages[0]!, body: "" }] },
    () => {},
    REQUEST,
  );
  assert.ok(textOf(empty).includes(S.thread.noBody), textOf(empty));
  assert.equal(byTag(empty, "section").length, 1);
});

test("the form has one button that asks for a card from the thread", () => {
  const form = byTag(root, "form").find((one) => one.attrs.id === "from-thread");
  assert.ok(form, "the form");
  const buttons = byTag(form, "button");
  assert.deepEqual(
    buttons.map((one) => [one.attrs.type, one.attrs.id, textOf(one)]),
    [["submit", "make-card", S.thread.makeCard]],
  );
  assert.equal(nameOf(form, buttons[0]!), S.thread.makeCard);
});

test("submitting the form asks for a card from this thread, once", () => {
  const { sent, send } = recorder();
  const form = byTag(thread(threadViewFixture, send, REQUEST), "form")[0]!;
  const fields = fieldsOf(form);
  form.on.submit?.(happening(fields));
  assert.deepEqual(sent, [
    {
      kind: "from-thread",
      account: threadViewFixture.account,
      id: threadViewFixture.id,
      request: REQUEST,
    },
  ]);
});

test("the form keeps the request key the core gave it, so a second submit asks once", () => {
  const form: VNode = byTag(
    thread(threadViewFixture, () => {}, REQUEST),
    "form",
  )[0]!;
  assert.equal(form.attrs["data-request"], REQUEST);
});
