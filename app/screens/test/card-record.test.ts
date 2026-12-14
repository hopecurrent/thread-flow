// SPDX-License-Identifier: LicenseRef-Proprietary
// A card whose record came to rest in a weave: what the card says of it, in
// the running weave's own words, drawn as text only (`specs/11-weaves.md`,
// section 2.6).
import assert from "node:assert/strict";
import { test } from "vitest";
import type { CardView } from "../../generated/CardView.ts";
import type { VNode } from "../src/h.ts";
import { card } from "../src/screens/card.ts";
import { S, count, fill } from "../src/strings.ts";
import { rendered } from "./draw.ts";
import { byTag, REQUEST, textOf, texts } from "./tree.ts";
import { cardPerson, cardRecordReturned, cardWaiting } from "./views.ts";

const drawn = (view: CardView): VNode => card(view, () => {}, REQUEST);
const recordOf = (view: CardView): VNode | undefined =>
  byTag(drawn(view), "section").find((node) => node.attrs.class === "record");
const returned = recordOf(cardRecordReturned);
assert.ok(returned, "the card shows the record that came back");
const weave = cardRecordReturned.weave!;

test("WEAVE-rest-returned: the card says the weave sent the record back", () => {
  assert.equal(textOf(byTag(returned, "h2")[0]!), S.card.record.returned);
});

test("WEAVE-rest-returned: the card shows the state's why as the reason", () => {
  const reason = byTag(returned, "p").find((p) => p.attrs.class === "reason")!;
  assert.equal(textOf(reason), weave.why);
});

test("WEAVE-rest-returned: the card shows each field of the record, its name beside its value", () => {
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
  assert.deepEqual(texts(block), [S.card.record.returned, S.card.record.noWhy]);
});

test("WEAVE-shown-as-text: the weave's words are text children, never markup, a link or a path to open", () => {
  assert.deepEqual(byTag(returned, "a", "b", "img", "button", "input").length, 0);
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
