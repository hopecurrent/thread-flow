// SPDX-License-Identifier: LicenseRef-Proprietary
// The card's screen sends the card to a weave: one control, with a choice
// among the weaves the person has added (`specs/11-weaves.md`,
// `WEAVE-send-intent`).
import assert from "node:assert/strict";
import { test } from "vitest";
import type { CardView } from "../../generated/CardView.ts";
import type { VNode } from "../src/h.ts";
import { card } from "../src/screens/card.ts";
import type { Send } from "../src/screens/send.ts";
import { S } from "../src/strings.ts";
import { byTag, control, fieldsOf, happening, recorder, REQUEST, textOf } from "./tree.ts";
import { cardDraftPlain, cardPerson, cardRecordWaiting, cardYesToWork } from "./views.ts";

const formOf = (view: CardView, send: Send = () => {}): VNode | undefined =>
  byTag(card(view, send, REQUEST), "form").find(
    (node) => node.attrs.id === `send-weave-${view.number}`,
  );
const weaves = cardPerson.weaves!;

test("WEAVE-send-intent: the card offers each weave the person has added, by name", () => {
  const options = byTag(formOf(cardPerson)!, "option");
  assert.deepEqual(
    options.map((option) => [option.attrs.value, textOf(option)]),
    weaves.map((one) => [one.id, one.name]),
  );
});

test("WEAVE-send-intent: sending names the card and the first weave when the person picks no other", () => {
  const { sent, send } = recorder();
  const form = formOf(cardPerson, send)!;
  form.on.submit?.(happening(fieldsOf(form)));
  assert.deepEqual(sent, [
    { kind: "send-to-weave", card: cardPerson.number, weave: weaves[0]!.id },
  ]);
});

test("WEAVE-send-intent: sending names the weave the person picked", () => {
  const { sent, send } = recorder();
  const form = formOf(cardPerson, send)!;
  const fields = fieldsOf(form);
  fields.elements[0]!.value = weaves[1]!.id;
  form.on.submit?.(happening(fields));
  assert.deepEqual(sent, [
    { kind: "send-to-weave", card: cardPerson.number, weave: weaves[1]!.id },
  ]);
});

test("WEAVE-send-intent: the submit does not leave the page", () => {
  const form = formOf(cardPerson)!;
  const event = happening(fieldsOf(form));
  form.on.submit?.(event);
  assert.equal(event.prevented, true);
});

test("WEAVE-send-intent: a form with no weave field sends nothing", () => {
  const { sent, send } = recorder();
  formOf(cardPerson, send)!.on.submit?.(happening({ elements: [] }));
  assert.deepEqual(sent, []);
});

test("WEAVE-send-intent: the choice has a label, and the button a name, from the catalog", () => {
  const root = card(cardPerson, () => {}, REQUEST);
  const form = formOf(cardPerson)!;
  const label = byTag(form, "label")[0]!;
  assert.equal(textOf(label), S.card.sendToWeave.weave);
  assert.equal(label.attrs.for, byTag(form, "select")[0]!.attrs.id);
  assert.equal(control(root, "button", S.card.sendToWeave.send).attrs.type, "submit");
});

test.each([
  ["with no weave added", cardYesToWork],
  ["with an empty list of weaves", { ...cardPerson, weaves: [] }],
  ["that waits", cardRecordWaiting],
  ["whose character is at work", { ...cardPerson, run: "working" as const }],
  ["whose character asks", { ...cardPerson, run: "asks" as const }],
  ["in draft", { ...cardDraftPlain, weaves }],
])("WEAVE-send-intent: a card %s offers no send to a weave", (_why, view) => {
  assert.equal(formOf(view), undefined);
});
