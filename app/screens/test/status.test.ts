// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { status } from "../src/screens/status.ts";
import type { Part } from "../../generated/Part.ts";
import { cost, fill, S, when } from "../src/strings.ts";
import type { VNode } from "../src/h.ts";
import { byTag, textOf } from "./tree.ts";
import { statusAll, statusEmpty, statusFaults } from "./views.ts";

const all = status(statusAll);
const rows = byTag(all, "li");

test("the status screen has its heading", () => {
  assert.equal(textOf(byTag(all, "h1")[0]!), S.status.heading);
});

test("every card is a row, in the core's order", () => {
  assert.equal(rows.length, statusAll.cards.length);
  const linked = rows.map((row) => byTag(row, "a")[0]!.attrs.href);
  assert.deepEqual(
    linked,
    statusAll.cards.map((card) => `#card/${String(card.number)}`),
  );
});

test("each row shows its status's icon and word, and the card's work", () => {
  statusAll.cards.forEach((card, at) => {
    const text = textOf(rows[at]!);
    assert.ok(text.includes(S.status.icon[card.status]), `${card.status}: ${text}`);
    assert.ok(text.includes(S.status.is[card.status]), `${card.status}: ${text}`);
    assert.ok(text.includes(card.what), text);
  });
});

test("the icon is hidden from a screen reader, which reads the word", () => {
  for (const row of rows) {
    const icon = byTag(row, "span").find((span) => span.attrs.class === "icon");
    assert.equal(icon?.attrs["aria-hidden"], "true");
  }
});

test("each row is marked with its status, for its colour", () => {
  statusAll.cards.forEach((card, at) => {
    assert.equal(rows[at]!.attrs.class, `status-${card.status}`);
  });
});

test("every status has an icon and a word, and no two share an icon", () => {
  const icons = Object.values(S.status.icon);
  assert.equal(new Set(icons).size, icons.length);
  assert.deepEqual(Object.keys(S.status.icon).sort(), Object.keys(S.status.is).sort());
});

test("with no card, the screen says so", () => {
  const empty = status(statusEmpty);
  assert.equal(byTag(empty, "li").length, 0);
  assert.ok(textOf(empty).includes(S.status.empty));
});

// What went wrong

const withFaults = status(statusFaults);
const faultRows = byTag(byTag(withFaults, "section")[0]!, "li");

const sectionOf = (root: VNode, name: string): VNode[] =>
  byTag(root, "section").filter((section) => section.attrs.class === name);

test("with no fault, the screen has no section for what went wrong", () => {
  assert.equal(sectionOf(all, "faults").length, 0);
  assert.equal(byTag(all, "h2").map(textOf).includes(S.status.faults), false);
});

test("what went wrong has its heading and one row for each fault, in the core's order", () => {
  assert.equal(textOf(byTag(withFaults, "h2")[0]!), S.status.faults);
  assert.equal(faultRows.length, statusFaults.faults.length);
  statusFaults.faults.forEach((fault, at) => {
    const words = textOf(faultRows[at]!);
    if (fault.text === null) assert.equal(byTag(faultRows[at]!, "span").length, 1, words);
    else assert.ok(words.includes(fault.text), fault.text);
  });
});

test("a fault's row names its part in the catalog's words, and when it happened", () => {
  statusFaults.faults.forEach((fault, at) => {
    const row = faultRows[at]!;
    assert.ok(textOf(row).includes(S.status.part[fault.part]), textOf(row));
    const time = byTag(row, "time")[0]!;
    assert.equal(time.attrs.datetime, fault.at);
    assert.equal(textOf(time), when(fault.at));
  });
});

test("a fault on a card links to the card, and a fault on none has no link", () => {
  const [onCard, onNone] = faultRows;
  const link = byTag(onCard!, "a")[0]!;
  assert.equal(link.attrs.href, "#card/6");
  assert.equal(textOf(link), fill(S.status.faultCard, { n: 6 }));
  assert.equal(link.attrs.id, "fault-0");
  assert.equal(byTag(onNone!, "a").length, 0);
});

test("a fault's link is not one of the cards the arrow keys walk", () => {
  for (const row of faultRows) {
    for (const link of byTag(row, "a")) assert.equal(link.attrs["data-card"], undefined);
  }
});

test("every part a fault can come from has its words", () => {
  const parts: Part[] = ["store", "session", "audit", "source", "host", "run"];
  assert.deepEqual(Object.keys(S.status.part).sort(), [...parts].sort());
});

// What the models cost.

const spendTables = byTag(sectionOf(all, "spend")[0]!, "table");

test("the spend has its heading, and a row for each key with today, this week, and this month", () => {
  const key = statusAll.spend.keys[0]!;
  const cells = byTag(byTag(spendTables[0]!, "tbody")[0]!, "tr")[0]!;
  assert.equal(textOf(byTag(sectionOf(all, "spend")[0]!, "h2")[0]!), S.status.spend);
  assert.deepEqual([...byTag(cells, "th"), ...byTag(cells, "td")].map(textOf), [
    key.key,
    cost(key.today),
    cost(key.week),
    cost(key.month),
  ]);
});

test("the spend has a row for each character's month", () => {
  const one = statusAll.spend.characters[0]!;
  const cells = byTag(byTag(spendTables[1]!, "tbody")[0]!, "tr")[0]!;
  assert.deepEqual([...byTag(cells, "th"), ...byTag(cells, "td")].map(textOf), [
    one.name,
    cost(one.month),
  ]);
});

test("with nothing spent this month, the screen has no section for spend", () => {
  assert.equal(sectionOf(status(statusEmpty), "spend").length, 0);
});

// `ATTN-own-list`: what wants the person is one section titled as their own
// work, so the machine's queue is never what the person reads.
test("what wants the person is one section titled as their own work", () => {
  const mine = status({
    ...statusAll,
    attention: {
      rows: [
        {
          kind: "blocked",
          card: 2,
          rule: "ATTN-blocked",
          what: "nothing can do this",
          unblocks: 0,
          group: 2,
        },
      ],
      working: 0,
      more: 0,
    },
  });
  const sections = sectionOf(mine, "mine");
  assert.equal(sections.length, 1);
  assert.equal(textOf(byTag(sections[0]!, "h2")[0]!), S.status.mine);
});
