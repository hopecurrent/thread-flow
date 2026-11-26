// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { cost, count, fill, money, S, when, who } from "../src/strings.ts";

test("fill sets each named value into the template", () => {
  assert.equal(fill("{a} and {b}, then {a}", { a: "one", b: 2 }), "one and 2, then one");
});

test("fill leaves a name it has no value for", () => {
  assert.equal(fill("{a} {missing}", { a: "x" }), "x {missing}");
});

test("fill does not fill a value's own braces again", () => {
  assert.equal(fill("{a} {b}", { a: "{b}", b: "x" }), "{b} x");
});

test("count takes the form for one", () => {
  assert.equal(count({ one: "{n} card", other: "{n} cards" }, 1), "1 card");
});

test("count takes the other form for none and for many", () => {
  assert.equal(count({ one: "{n} card", other: "{n} cards" }, 0), "0 cards");
  assert.equal(count({ one: "{n} card", other: "{n} cards" }, 7), "7 cards");
});

test("when writes a time as the system writes dates", () => {
  const iso = "2026-11-20T09:15:00Z";
  const system = new Date(iso).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
  assert.equal(when(iso), system);
  assert.notEqual(when(iso), iso);
});

test("who names the person in the catalog's word", () => {
  assert.equal(who({ kind: "person" }), S.person);
});

test("who names a character by its name", () => {
  assert.equal(who({ kind: "character", name: "Rowan" }), "Rowan");
});

test.each([
  [0, "$0.00"],
  [42, "$0.00"],
  [2_940, "$0.0029"],
  [125_000, "$0.125"],
  [1_234_567, "$1.23"],
])("money writes %i millionths of a dollar as %s", (micros, shown) => {
  assert.equal(money(micros), shown);
});

const spent = {
  requests: 3,
  micro_usd: 2_940,
  estimated_micro_usd: 0,
  unpriced: 0,
  input_tokens: 0,
  output_tokens: 0,
};
const amount = fill(S.cost.billed, { money: money(2_940) });
const withTokens = fill(S.cost.withTokens, {
  amount,
  tokens: count(S.cost.tokens, 1_234),
});

test.each([
  [spent, amount],
  [{ ...spent, estimated_micro_usd: 900 }, fill(S.cost.about, { money: money(2_940) })],
  [{ ...spent, input_tokens: 1_234 }, withTokens],
  [
    { ...spent, unpriced: 2 },
    fill(S.cost.withUnpriced, {
      amount,
      unpriced: count(S.cost.unpriced, 2),
    }),
  ],
])(
  "cost says when part of it is an estimate and how many requests have no price",
  (view, shown) => {
    assert.equal(cost(view), shown);
  },
);
