// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import type { VNode } from "../src/h.ts";
import { newCard } from "../src/screens/new.ts";
import { S } from "../src/strings.ts";
import {
  byTag,
  field,
  fieldsOf,
  happening,
  nameOf,
  recorder,
  REQUEST,
  textOf,
  times,
} from "./tree.ts";
import { newModel, newNoModel } from "./views.ts";

const plain = newCard(newModel, () => {}, REQUEST);
const formOf = (root: VNode): VNode => byTag(root, "form")[0]!;

/** Draws the screen, lets the test fill it, and submits it. */
function submit(text: string): ReturnType<typeof recorder>["sent"] {
  const { sent, send } = recorder();
  const form = formOf(newCard(newModel, send, REQUEST));
  const fields = fieldsOf(form);
  field(fields, "what").value = text;
  form.on.submit?.(happening(fields));
  return sent;
}

test("the screen has one line for the work, labelled, no longer than the core's limit", () => {
  const inputs = byTag(plain, "input");
  assert.equal(inputs.length, 1);
  assert.equal(inputs[0]!.attrs.type, "text");
  assert.equal(nameOf(plain, inputs[0]!), S.new.what);
  assert.equal(inputs[0]!.attrs.maxlength, "1000");
});

test("the screen has no drop-down, radio button or checkbox", () => {
  for (const root of [plain, newCard(newNoModel, () => {}, REQUEST)]) {
    assert.equal(byTag(root, "select").length, 0);
    const kinds = byTag(root, "input").map((input) => input.attrs.type);
    assert.ok(!kinds.includes("radio") && !kinds.includes("checkbox"), String(kinds));
  }
});

test("the screen has one send button, and it submits", () => {
  assert.deepEqual(
    byTag(plain, "button").map((button) => [button.attrs.type, textOf(button)]),
    [["submit", S.new.send]],
  );
});

test("the screen has one h1", () => {
  assert.deepEqual(byTag(plain, "h1").map(textOf), [S.new.heading]);
});

test("sending says the work, with no card, and the form's key", () => {
  assert.deepEqual(submit("Order the flowers"), [
    { kind: "say", text: "Order the flowers", request: REQUEST },
  ]);
});

test("an empty line sends nothing and takes the focus", () => {
  for (const text of ["", "  \n "]) {
    const { sent, send } = recorder();
    const form = formOf(newCard(newModel, send, REQUEST));
    const fields = fieldsOf(form);
    field(fields, "what").value = text;
    form.on.submit?.(happening(fields));
    assert.deepEqual(sent, []);
    assert.equal(field(fields, "what").focused, 1);
  }
});

test("the key sent is the one on the form, so a form drawn again over it keeps its key", () => {
  const { sent, send } = recorder();
  const form = formOf(newCard(newModel, send, "a-later-key"));
  const fields = { ...fieldsOf(form), dataset: { request: "the-first-key" } };
  field(fields, "what").value = "Order the flowers";
  form.on.submit?.(happening(fields));
  assert.equal(sent[0]?.kind === "say" && sent[0].request, "the-first-key");
});

test("with a model set, the screen says nothing about a model", () => {
  assert.equal(times(plain, S.new.noModel), 0);
});

test("with no model set, one line says so and describes the line", () => {
  const root = newCard(newNoModel, () => {}, REQUEST);
  assert.equal(times(root, S.new.noModel), 1);
  const input = byTag(root, "input")[0]!;
  const line = byTag(root, "p").find((p) => textOf(p) === S.new.noModel);
  assert.equal(input.attrs["aria-describedby"], line?.attrs.id);
});
