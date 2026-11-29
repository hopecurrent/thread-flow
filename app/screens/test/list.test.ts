// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import type { AdviceView } from "../../generated/AdviceView.ts";
import type { VNode } from "../src/h.ts";
import { list } from "../src/screens/list.ts";
import { S } from "../src/strings.ts";
import { byTag, textOf, texts, times } from "./tree.ts";
import { listEmpty, listFull } from "./views.ts";

const full = list(listFull);
const rows = byTag(full, "li");
const rowOf = (number: number): VNode => {
  const row = rows.find((li) => byTag(li, "a")[0]?.attrs.href === `#card/${number}`);
  assert.ok(row, String(number));
  return row;
};
const factsOf = (number: number): string[] => byTag(rowOf(number), "span").map(textOf);

test("the list is a ul with one row for each card, in the order given", () => {
  assert.equal(byTag(full, "ul").length, 1);
  assert.equal(byTag(full, "table").length, 0);
  assert.deepEqual(
    byTag(full, "a").map((a) => a.attrs.href),
    listFull.cards.map((card) => `#card/${card.number}`),
  );
});

test("each row is one link whose name is the card's work, written once", () => {
  for (const card of listFull.cards) {
    const links = byTag(rowOf(card.number), "a");
    assert.equal(links.length, 1);
    assert.equal(textOf(links[0]!), card.what);
    assert.equal(times(full, card.what), 1);
  }
});

test("a card that needs the person says what it needs, first in its row and marked", () => {
  const wanted = [
    [5, S.owed["yes-to-work"]],
    [8, S.owed.answer],
    [9, S.owed["yes-to-terms"]],
    [11, S.owed["yes-to-action"]],
  ] as const;
  for (const [number, words] of wanted) {
    const row = rowOf(number);
    const first = row.children[0];
    assert.ok(typeof first === "object");
    assert.equal(first.tag, "strong");
    assert.equal(textOf(first), words);
    assert.equal(row.attrs.class, "owes");
  }
});

test("a card that needs nothing from the person carries no such mark", () => {
  const row = rowOf(12);
  assert.equal(byTag(row, "strong").length, 0);
  assert.equal(row.attrs.class, undefined);
});

test("a row says the card's state in the catalog's word", () => {
  assert.equal(factsOf(5)[0], S.state["reported-done"]);
  assert.equal(factsOf(9)[0], S.state.countered);
});

test("a row says the person does the card, in the catalog's word for the person", () => {
  assert.ok(factsOf(8).includes(`done by ${S.person}`));
});

test("a row names the character that does the card", () => {
  assert.ok(factsOf(12).includes("done by Juniper"));
});

test("a row says a card waits only when it does", () => {
  assert.ok(factsOf(13).includes(S.list.waits));
  assert.ok(!factsOf(12).includes(S.list.waits));
  assert.ok(!factsOf(16).includes(S.list.waits));
});

test("a row says what the character is doing, for each activity but idle", () => {
  assert.ok(factsOf(11).includes(S.run.asks));
  assert.ok(factsOf(12).includes(S.run.working));
  assert.ok(factsOf(13).includes(S.run.queued));
  assert.ok(factsOf(14).includes(S.run["no-model"]));
  assert.ok(factsOf(15).includes(S.run["host-down"]));
  assert.ok(!factsOf(8).includes(S.run.idle));
});

test("a row counts the cards that use its result, when there are any", () => {
  assert.ok(factsOf(5).includes("2 cards use its result"));
  assert.ok(factsOf(8).includes("1 card uses its result"));
  assert.deepEqual(factsOf(9), [S.state.countered, "done by Rowan"]);
});

test("a row's facts describe its link", () => {
  const row = rowOf(5);
  const facts = byTag(row, "p")[0]!;
  assert.equal(byTag(row, "a")[0]!.attrs["aria-describedby"], facts.attrs.id);
});

test("the list says how many unfinished cards it leaves out, in one line", () => {
  assert.equal(times(full, "3 more not shown"), 1);
});

test("the list says how many cards are finished, in one line", () => {
  assert.equal(times(full, "12 finished"), 1);
});

test("an empty list says so in one line and nothing else but its heading", () => {
  assert.deepEqual(texts(list(listEmpty)), [S.list.heading, S.list.empty]);
});

test("the dealer's advice is a section with the order, the move, and the wait", () => {
  const advice: AdviceView = {
    rows: [
      {
        order: 0,
        card: 5,
        what: "call the venue",
        action: "promise",
        rule: "ATTN-answer",
        tie: { start: 0, end: 2 },
      },
      {
        order: 1,
        card: 9,
        what: "book the room",
        rule: "ATTN-wait-expired",
        wait: { on: "person", what: "ada@example.invalid" },
        tie: { start: 1, end: 2 },
      },
    ],
    sentence: "Call the venue first.",
  };
  const drawn = list({ ...listFull, advice });
  const section = byTag(drawn, "section").find((one) => one.attrs.class === "advice");
  assert.ok(section);
  const rows = byTag(section, "p").filter((one) => one.attrs.class === "advice-row");
  assert.equal(rows.length, 2);
  assert.ok(textOf(rows[0]!).includes("call the venue"));
  assert.ok(textOf(rows[0]!).includes(S.card.move.promise));
  assert.ok(textOf(rows[1]!).includes("ada@example.invalid"));
  assert.ok(textOf(section).includes(advice.sentence!));
});

test("the list has one h1", () => {
  assert.equal(byTag(full, "h1").length, 1);
  assert.equal(byTag(list(listEmpty), "h1").length, 1);
});
