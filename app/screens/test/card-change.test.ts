// SPDX-License-Identifier: LicenseRef-Proprietary
// The person sees what a card's branch changes (`RUN-change-shown`).
import assert from "node:assert/strict";
import { test } from "vitest";
import type { CardView } from "../../generated/CardView.ts";
import { card } from "../src/screens/card.ts";
import { S } from "../src/strings.ts";
import { byTag, REQUEST, textOf } from "./tree.ts";
import { cardPerson } from "./views.ts";

const TEXT = "--- a/note.txt\n+++ b/note.txt\n-<b>old</b>\n+new";
const drawn = (change?: CardView["change"]) =>
  card({ ...cardPerson, ...(change && { change }) }, () => {}, REQUEST);

test("RUN-change-shown: the change is shown as it is, as text", () => {
  const root = drawn({ text: TEXT, more: false });
  assert.deepEqual(byTag(root, "pre").map(textOf), [TEXT]);
  assert.ok(!textOf(root).includes(S.card.changeMore));
});

test("RUN-change-shown: a change that was cut says so", () => {
  assert.ok(textOf(drawn({ text: TEXT, more: true })).includes(S.card.changeMore));
});

test("RUN-change-shown: a card that changes nothing shows none", () => {
  assert.deepEqual(byTag(drawn(), "pre"), []);
});

test("GATE-run: a gate that failed shows what it said last", () => {
  const gate = { folder: "code", sha: "abc", outcome: "red" as const, log_tail: "1 test failed" };
  const root = card({ ...cardPerson, gate }, () => {}, REQUEST);
  assert.deepEqual(byTag(root, "pre").map(textOf), ["1 test failed"]);
});
