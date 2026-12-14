// SPDX-License-Identifier: LicenseRef-Proprietary
// A card whose record came to rest in a weave: what the card says of it, in
// the running weave's own words, drawn as text only (`specs/11-weaves.md`,
// section 2.6).
import assert from "node:assert/strict";
import { test } from "vitest";
import type { CardView } from "../../generated/CardView.ts";
import type { VNode } from "../src/h.ts";
import { card } from "../src/screens/card.ts";
import type { Send } from "../src/screens/send.ts";
import { S, count, fill } from "../src/strings.ts";
import { rendered } from "./draw.ts";
import { byTag, field, fieldsOf, happening, recorder, REQUEST, textOf, texts } from "./tree.ts";
import {
  cardPerson,
  cardRecordAnswerFailed,
  cardRecordFailed,
  cardRecordFinished,
  cardRecordForwarded,
  cardRecordNoRest,
  cardRecordReturned,
  cardRecordWaiting,
  cardWaiting,
} from "./views.ts";

const drawn = (view: CardView): VNode => card(view, () => {}, REQUEST);
const recordOf = (view: CardView): VNode | undefined =>
  byTag(drawn(view), "section").find((node) => node.attrs.class === "record");
const returned = recordOf(cardRecordReturned);
assert.ok(returned, "the card shows the record that came back");
const weave = cardRecordReturned.weave!;

test("WEAVE-rest-returned: the card says the weave sent the record back", () => {
  assert.equal(textOf(byTag(returned, "h2")[0]!), S.card.record.rest.returned);
});

test("WEAVE-rest-returned: the card shows the state's why as the reason", () => {
  const reason = byTag(returned, "p").find((p) => p.attrs.class === "reason")!;
  assert.equal(textOf(reason), weave.why);
});

test("WEAVE-rest-returned: the card shows each field of the record, its name beside its value", () => {
  assert.ok(texts(returned).includes(S.card.record.fields.returned));
  const list = byTag(returned, "dl")[0]!;
  assert.deepEqual(
    byTag(list, "dt").map(textOf),
    weave.fields!.map((field) => field.name),
  );
  assert.deepEqual(
    byTag(list, "dd").map(textOf),
    weave.fields!.map((field) => field.text),
  );
});

test("WEAVE-rest-returned: the card names the state the record rests in, and counts the fields it leaves out", () => {
  const said = texts(returned);
  assert.ok(said.includes(fill(S.card.record.state, { state: weave.state! })), said.join("|"));
  assert.ok(said.includes(count(S.card.record.fieldsMore, weave.fields_more)), said.join("|"));
});

test("WEAVE-rest-returned: a record with no why, no state named and no field says so and no more", () => {
  const quiet = { weave: weave.weave, record: weave.record, asks: true, fields_more: 0 };
  const block = recordOf({ ...cardRecordReturned, weave: quiet })!;
  const reason = byTag(block, "p").find((p) => p.attrs.class === "reason")!;
  assert.equal(textOf(reason), S.card.record.noWhy);
  assert.deepEqual(texts(block), [
    S.card.record.rest.returned,
    S.card.record.noWhy,
    S.card.record.answer,
    S.card.record.answerSend,
  ]);
});

test("WEAVE-shown-as-text: the weave's words are text children, never markup, a link or a path to open", () => {
  assert.deepEqual(byTag(returned, "a", "b", "img").length, 0);
  const html = rendered(cardRecordReturned);
  assert.ok(html.includes("&lt;b&gt;see&lt;/b&gt; [the jig](file:///tmp/jig)"), html);
  assert.ok(!html.includes('href="file:'), html);
});

test("WEAVE-rest-returned: a card that asks about its record does not say it waits for a reply from outside", () => {
  assert.equal(texts(drawn(cardRecordReturned)).includes(S.card.waiting), false);
  assert.equal(texts(drawn(cardWaiting)).includes(S.card.waiting), true);
});

test("WEAVE-rest-returned: a card that was sent to no weave, or whose record does not ask, shows no record", () => {
  assert.equal(recordOf(cardPerson), undefined);
  const moving = { weave: weave.weave, record: weave.record, fields_more: 0 };
  assert.equal(recordOf({ ...cardRecordReturned, weave: moving }), undefined);
});

// ------------------------------------------------- the answer goes back

const answerBox = (view: CardView, send: Send = () => {}): VNode =>
  byTag(card(view, send, REQUEST), "form").find(
    (node) => node.attrs.id === `record-answer-${view.number}`,
  )!;

test("WEAVE-answer: answering sends the answer with the card and a request key, as any answer goes", () => {
  const { sent, send } = recorder();
  const form = answerBox(cardRecordReturned, send);
  const fields = fieldsOf(form);
  field(fields, `record-answer-text-${cardRecordReturned.number}`).value = "the coarse stone";
  form.on.submit?.(happening(fields));
  assert.deepEqual(sent, [
    {
      kind: "answer",
      card: cardRecordReturned.number,
      text: "the coarse stone",
      request: REQUEST,
    },
  ]);
});

test("WEAVE-answer: a blank answer is not sent, and the box takes the focus back", () => {
  const { sent, send } = recorder();
  const form = answerBox(cardRecordReturned, send);
  const fields = fieldsOf(form);
  const text = field(fields, `record-answer-text-${cardRecordReturned.number}`);
  text.value = "  ";
  form.on.submit?.(happening(fields));
  assert.deepEqual(sent, []);
  assert.equal(text.focused, 1);
});

test("WEAVE-answer: the answer box has a label and a button of its own from the catalog", () => {
  const form = answerBox(cardRecordReturned);
  const box = byTag(form, "input")[0]!;
  const label = byTag(form, "label")[0]!;
  assert.equal(textOf(label), S.card.record.answer);
  assert.equal(label.attrs.for, box.attrs.id);
  assert.equal(box.attrs.value, undefined);
  assert.equal(textOf(byTag(form, "button")[0]!), S.card.record.answerSend);
});

test("WEAVE-answer-failed: an answer that did not arrive stays in the box, and stays after it is sent again", () => {
  const { sent, send } = recorder();
  const form = answerBox(cardRecordAnswerFailed, send);
  const fields = fieldsOf(form);
  const text = field(fields, `record-answer-text-${cardRecordAnswerFailed.number}`);
  assert.equal(text.value, cardRecordAnswerFailed.weave!.answer);
  form.on.submit?.(happening(fields));
  assert.equal(sent.length, 1);
  assert.equal(text.value, cardRecordAnswerFailed.weave!.answer);
});

test("WEAVE-answer-failed: the card says the answer did not reach the weave, with the reason, as an alert", () => {
  const block = recordOf(cardRecordAnswerFailed)!;
  const alert = byTag(block, "p").find((p) => p.attrs.role === "alert")!;
  assert.equal(
    textOf(alert),
    fill(S.card.record.answerFailed, { reason: cardRecordAnswerFailed.weave!.trouble! }),
  );
  assert.equal(
    byTag(returned, "p").some((p) => p.attrs.role === "alert"),
    false,
  );
});

// ------------------------------------------- finished, failed, forwarded

const AT_REST = [
  ["finished", cardRecordFinished],
  ["failed", cardRecordFailed],
  ["forwarded", cardRecordForwarded],
] as const;

test.each(AT_REST)(
  "WEAVE-rest-%s: the card says how the record rests, the state, the why, and the fields as text",
  (rest, view) => {
    const block = recordOf(view)!;
    const shown = view.weave!;
    const said = texts(block);
    assert.equal(textOf(byTag(block, "h2")[0]!), S.card.record.rest[rest]);
    assert.ok(said.includes(fill(S.card.record.state, { state: shown.state! })), said.join("|"));
    assert.ok(said.includes(shown.why!), said.join("|"));
    assert.ok(said.includes(S.card.record.fields[rest]), said.join("|"));
    assert.deepEqual(
      byTag(block, "dd").map(textOf),
      shown.fields!.map((one) => one.text),
    );
  },
);

test.each(AT_REST)(
  "WEAVE-rest-%s: a record at rest that does not ask has no answer box, and no control at all",
  (_rest, view) => {
    assert.equal(byTag(recordOf(view)!, "form", "input", "button", "a").length, 0);
  },
);

test("WEAVE-rest-forwarded: the card says in words that the weave forwarded the record, and only then", () => {
  assert.ok(texts(recordOf(cardRecordForwarded)!).includes(S.card.record.forwarded));
  assert.equal(texts(recordOf(cardRecordFinished)!).includes(S.card.record.forwarded), false);
});

test("WEAVE-rest-not-done: a record at rest leaves the card's own state and moves as they were", () => {
  const root = drawn(cardRecordFinished);
  assert.ok(texts(root).includes(S.state.requested));
  assert.ok(byTag(root, "button").map(textOf).includes(S.card.move.promise));
});

test("WEAVE-shown-as-text: a failed record's words with markup and a path are drawn as text", () => {
  const html = rendered(cardRecordFailed);
  assert.ok(html.includes("&lt;i&gt;near&lt;/i&gt; the tang, see ./photos/crack.png"), html);
  assert.equal(byTag(recordOf(cardRecordFailed)!, "i", "a", "img").length, 0);
});

test("WEAVE-rest-finished: a record the view does not say is at rest shows no record section", () => {
  const shown = cardRecordFinished.weave!;
  const moving = { weave: shown.weave, record: shown.record, rest: shown.rest!, fields_more: 0 };
  assert.equal(recordOf({ ...cardRecordFinished, weave: moving }), undefined);
});

// ------------------------------------------------------------ no `rests`

test("WEAVE-rest-none: a record at rest in a state that says no rests shows the state's name and the fields as they are", () => {
  const block = recordOf(cardRecordNoRest)!;
  const shown = cardRecordNoRest.weave!;
  assert.deepEqual(texts(block), [
    S.card.record.rest.none,
    fill(S.card.record.state, { state: shown.state! }),
    S.card.record.fields.none,
    ...shown.fields!.flatMap((one) => [one.name, one.text]),
  ]);
});

test("WEAVE-rest-none: the card shows a why when the state says one, and never says one is missing", () => {
  const withWhy = { ...cardRecordNoRest.weave!, why: "It is set aside." };
  const said = texts(recordOf({ ...cardRecordNoRest, weave: withWhy })!);
  assert.ok(said.includes("It is set aside."), said.join("|"));
  assert.equal(texts(recordOf(cardRecordNoRest)!).includes(S.card.record.noWhy), false);
});

test("WEAVE-rest-none: a record at rest with no kind of rest has no answer box", () => {
  assert.equal(byTag(recordOf(cardRecordNoRest)!, "form", "input", "button", "a").length, 0);
});

// ------------------------------------------- the card waits on the weave

const moving = cardRecordWaiting.weave!;
const waitsOf = (view: CardView): VNode | undefined =>
  byTag(drawn(view), "section").find((node) => node.attrs.class === "record-waits");

test("WEAVE-ask-moving: a card that waits on its record says it waits on the weave, by the weave's name", () => {
  const said = texts(waitsOf(cardRecordWaiting)!);
  assert.equal(said[0], fill(S.card.record.waiting, { weave: "The anvil" }));
});

test("WEAVE-ask-moving: a card that waits on its record does not say it waits for a reply from outside", () => {
  assert.equal(texts(drawn(cardRecordWaiting)).includes(S.card.waiting), false);
});

test("WEAVE-ask-moving: the waiting card names the state the record was last read in, and the weave's why for it", () => {
  assert.deepEqual(texts(waitsOf(cardRecordWaiting)!).slice(1), [
    fill(S.card.record.waitingState, { state: moving.state! }),
    moving.why,
  ]);
});

test("WEAVE-ask-moving: before the first read the waiting card names the weave and no state", () => {
  const unread = { weave: moving.weave, record: moving.record, fields_more: 0, waits: true };
  assert.deepEqual(texts(waitsOf({ ...cardRecordWaiting, weave: unread })!), [
    fill(S.card.record.waiting, { weave: "The anvil" }),
  ]);
});

test("WEAVE-ask-moving: a weave the person has since removed is named by its id", () => {
  const said = texts(waitsOf({ ...cardRecordWaiting, weaves: [] })!);
  assert.equal(said[0], fill(S.card.record.waiting, { weave: moving.weave }));
});

test("WEAVE-ask-trouble: a read that failed shows its reason while the card waits", () => {
  const troubled = { ...moving, trouble: "Unreachable: no connection" };
  const said = texts(waitsOf({ ...cardRecordWaiting, weave: troubled })!);
  assert.equal(said.at(-1), fill(S.card.record.readFailed, { reason: troubled.trouble }));
});

test("WEAVE-wait: a card sent to a weave before that now waits on something else waits for a reply from outside", () => {
  const elsewhere = { ...cardRecordWaiting, weave: { ...moving, waits: false } };
  assert.equal(waitsOf(elsewhere), undefined);
  assert.equal(texts(drawn(elsewhere)).includes(S.card.waiting), true);
});

test("WEAVE-shown-as-text: the waiting card draws the weave's words as text, never as markup or a link", () => {
  const sly = { ...moving, state: "<b>x</b>", why: "[go](file:///tmp/x)" };
  const html = rendered({ ...cardRecordWaiting, weave: sly });
  assert.ok(html.includes("&lt;b&gt;x&lt;/b&gt;"), html);
  assert.ok(!html.includes('href="file:'), html);
});
