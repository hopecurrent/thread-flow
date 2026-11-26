// SPDX-License-Identifier: LicenseRef-Proprietary
// The home screen: one card, why it is first, and the way past it. Nothing here decides the order; the core does.
import assert from "node:assert/strict";
import { test } from "vitest";
import type { CardRow } from "../../generated/CardRow.ts";
import { home } from "../src/screens/home.ts";
import { count, S } from "../src/strings.ts";
import { byTag, click, recorder, textOf } from "./tree.ts";
import { listEmpty, listFull } from "./views.ts";

const drawn = home(listFull, () => {});
const top = listFull.cards[0]!;

test("the home screen shows one card, the one the core put first", () => {
  assert.equal(byTag(drawn, "h1").length, 1);
  assert.equal(textOf(byTag(drawn, "h1")[0]!), top.what);
});

test("a card that needs the person says so, first", () => {
  const owed: CardRow = { ...top, owed: "yes-to-work" };
  const one = home({ ...listFull, cards: [owed] }, () => {});
  const first = byTag(one, "section")[0]!.children[0];
  assert.ok(typeof first === "object");
  assert.equal(first.tag, "p");
  assert.equal(textOf(first), S.owed["yes-to-work"]);
});

test("the screen says why this card is the one", () => {
  const withoutNeed = (row: CardRow): CardRow => {
    const { owed, ...rest } = row;
    return owed === undefined ? row : rest;
  };
  const waited: CardRow = { ...withoutNeed(top), waiting: 3 };
  const one = home({ ...listFull, cards: [waited] }, () => {});
  assert.ok(textOf(one).includes(count(S.home.why.waiting, 3)));
  const first: CardRow = { ...withoutNeed(top), waiting: 0 };
  assert.ok(textOf(home({ ...listFull, cards: [first] }, () => {})).includes(S.home.why.first));
});

test("the rest wait behind it, counted and not drawn", () => {
  const behind = listFull.cards.length - 1;
  assert.ok(textOf(drawn).includes(count(S.home.more, behind)));
  assert.equal(byTag(drawn, "h1").length, 1, "still one card");
});

test("opening the card is a link, and Later is a button that leaves it", () => {
  const { sent, send } = recorder();
  const one = home(listFull, send);
  const open = byTag(one, "a").find((a) => a.attrs.href === `#card/${top.number}`);
  assert.ok(open, "the card opens");
  assert.equal(textOf(open), S.home.open);
  const later = byTag(one, "button").find(
    (button) => button.attrs.id === `home-later-${top.number}`,
  )!;
  assert.equal(textOf(later), S.home.later);
  click(later);
  assert.deepEqual(sent, [{ kind: "later", card: top.number }]);
});

test("with nothing wanting the person, the screen says so and offers the way in", () => {
  const one = home(listEmpty, () => {});
  assert.ok(textOf(one).includes(S.home.empty));
  assert.equal(byTag(one, "h1").length, 0);
  assert.equal(byTag(one, "a")[0]?.attrs.href, "#new");
});

test("every control has an id, so the focus outlives a view drawn again", () => {
  for (const at of byTag(drawn, "a", "button")) assert.equal(typeof at.attrs.id, "string");
});
