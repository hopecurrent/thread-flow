// SPDX-License-Identifier: LicenseRef-Proprietary
// The recorded views: they load, and the checker that guards them refuses a
// view the generated types would refuse.
import assert from "node:assert/strict";
import { test } from "vitest";
import { ALL, checkScreen, listFull } from "./views.ts";

test("every recorded view passes its check and keeps its kind", () => {
  for (const [name, view] of Object.entries(ALL)) {
    assert.deepEqual(checkScreen(structuredClone(view)), view, name);
  }
});

test("the full list holds every owed, run and ready variant", () => {
  const seen = (pick: (card: (typeof listFull.cards)[number]) => string | undefined) =>
    new Set(listFull.cards.map(pick));
  assert.deepEqual(
    seen((card) => card.owed),
    new Set(["yes-to-work", "answer", "yes-to-terms", "yes-to-action", undefined]),
  );
  assert.deepEqual(
    seen((card) => card.run),
    new Set(["idle", "asks", "working", "queued", "no-model", "host-down"]),
  );
  assert.deepEqual(
    seen((card) => card.ready),
    new Set(["ready", "waits", "ended"]),
  );
});

test("a view with a word the types do not know is refused", () => {
  assert.throws(() => checkScreen({ ...listFull, cards: [{ ...listFull.cards[0], run: "busy" }] }));
});

test("a view with a field the types do not know is refused", () => {
  assert.throws(() => checkScreen({ ...listFull, waitsOn: [] }));
});

test("a view with a field missing is refused", () => {
  assert.throws(() => checkScreen({ kind: "list", cards: [], more: 0 }));
});
