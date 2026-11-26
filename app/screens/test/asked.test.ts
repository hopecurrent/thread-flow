// SPDX-License-Identifier: LicenseRef-Proprietary
// A card whose character stopped on a question: the card says what it asks,
// and the box that answers starts the character again.
import assert from "node:assert/strict";
import { test } from "vitest";
import { rail } from "../src/screens/rail.ts";
import { card } from "../src/screens/card.ts";
import { S } from "../src/strings.ts";
import { byTag, click, field, fieldsOf, happening, recorder, textOf, walk } from "./tree.ts";
import { cardAsked, cardFailed, cardPerson } from "./views.ts";
import { REQUEST } from "./tree.ts";

const section = byTag(
  card(cardAsked, () => {}, REQUEST),
  "section",
).find((node) => node.attrs.class === "asked");
assert.ok(section, "the card shows the question it stopped on");

test("the card says what its character asked, once", () => {
  const question = textOf(byTag(section, "p").find((p) => p.attrs.class === "question")!);
  assert.equal(question, cardAsked.asked);
});

test("answering sends the answer with the card and a request key", () => {
  const { sent, send } = recorder();
  const drawn = card(cardAsked, send, REQUEST);
  const block = byTag(drawn, "section").find((node) => node.attrs.class === "asked")!;
  const form = byTag(block, "form")[0]!;
  const fields = fieldsOf(form);
  field(fields, `answer-text-${cardAsked.number}`).value = "friday, in the morning";
  form.on.submit?.(happening(fields));
  assert.deepEqual(sent, [
    {
      kind: "answer",
      card: cardAsked.number,
      text: "friday, in the morning",
      request: REQUEST,
    },
  ]);
});

test("a blank answer is not sent, and the box takes the focus back", () => {
  const { sent, send } = recorder();
  const drawn = card(cardAsked, send, REQUEST);
  const form = byTag(drawn, "form").find((node) => node.attrs.id === `answer-${cardAsked.number}`)!;
  const fields = fieldsOf(form);
  const text = field(fields, `answer-text-${cardAsked.number}`);
  text.value = "   ";
  form.on.submit?.(happening(fields));
  assert.deepEqual(sent, []);
  assert.equal(text.focused, 1);
});

test("a card that asks nothing shows no answer box", () => {
  const drawn = card(cardPerson, () => {}, REQUEST);
  assert.equal(byTag(drawn, "section").filter((node) => node.attrs.class === "asked").length, 0);
});

test("the rail says the character asks, and never takes the screen", () => {
  const line = textOf(rail(cardAsked.attention));
  assert.ok(line.includes(S.rail.kind.question), line);
  assert.equal(byTag(rail(cardAsked.attention), "a").length, 0);
  assert.equal(
    walk(rail(cardAsked.attention)).filter((at) => Object.keys(at.on).length > 0).length,
    0,
  );
});

test("the answer box is a control with a key and a name from the catalog", () => {
  const box = byTag(section, "input")[0]!;
  assert.equal(box.attrs.type, "text");
  assert.equal(box.attrs["aria-required"], "true");
  const label = byTag(section, "label")[0]!;
  assert.equal(textOf(label), S.card.answer);
  assert.equal(label.attrs.for, box.attrs.id);
  assert.equal(textOf(byTag(section, "button")[0]!), S.card.answerSend);
});

// ------------------------------------------------------------ a failed try

test("a card whose run failed offers the try again, which writes a new card", () => {
  const { sent, send } = recorder();
  const drawn = card(cardFailed, send, REQUEST);
  const block = byTag(drawn, "section").find((node) => node.attrs.class === "failed");
  assert.ok(block, "the card says the try ended");
  assert.equal(textOf(byTag(block, "h2")[0]!), S.card.failed);
  const retry = byTag(block, "button")[0]!;
  assert.equal(textOf(retry), S.card.retry);
  click(retry);
  assert.deepEqual(sent, [{ kind: "retry", card: cardFailed.number }]);
});

test("a card that is not a failed try shows no try again", () => {
  const drawn = card(cardPerson, () => {}, REQUEST);
  assert.equal(byTag(drawn, "section").filter((node) => node.attrs.class === "failed").length, 0);
});
