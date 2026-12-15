// SPDX-License-Identifier: LicenseRef-Proprietary
// Which way a card goes before its doer starts (`specs/11-weaves.md`,
// `WEAVE-first-view`).
import assert from "node:assert/strict";
import { test } from "vitest";
import type { CardView } from "../../generated/CardView.ts";
import { card } from "../src/screens/card.ts";
import { REQUEST, textOf } from "./tree.ts";
import { cardDraftPlain, cardPerson } from "./views.ts";

const shown = (view: CardView): string => textOf(card(view, () => {}, REQUEST));
const weaves = cardPerson.weaves!;
const first = { weave: "loom", name: "The loom", stands: "ahead" } as const;
const coder = { kind: "character", name: "Coder" } as const;
const draft = { ...cardDraftPlain.draft!, picked: coder };

test("WEAVE-first-view: a draft says the weave and then the doer", () => {
  const text = shown({ ...cardDraftPlain, weaves, first, draft });
  assert.match(text, /First through The loom, then Coder\./);
});

test("WEAVE-first-view: a draft with no doer yet says whoever does it", () => {
  const text = shown({ ...cardDraftPlain, weaves, first });
  assert.match(text, /First through The loom, then whoever does it\./);
});

test("WEAVE-first-view: a draft that goes through none says it goes straight to its doer", () => {
  const text = shown({ ...cardDraftPlain, weaves, draft });
  assert.match(text, /Straight to Coder\./);
});

test("WEAVE-first-view: with no weave added a draft says nothing of the way", () => {
  assert.doesNotMatch(shown({ ...cardDraftPlain, draft }), /Straight to|First through/);
});

test.each([
  ["ahead", false, /It goes through The loom first/],
  ["stopped", false, /did not come through The loom, so Coder has not started/],
] as const)("WEAVE-first-view: an added card that is %s says so", (stands, waiting, says) => {
  const view = { ...cardPerson, doer: coder, waiting, first: { ...first, stands } };
  assert.match(shown(view), says);
});

test.each([
  ["there", true],
  ["through", false],
] as const)("WEAVE-first-view: a card that is %s leaves it to the record", (stands, waiting) => {
  const view = { ...cardPerson, doer: coder, waiting, first: { ...first, stands } };
  assert.doesNotMatch(shown(view), /goes through The loom|come through The loom/);
});
