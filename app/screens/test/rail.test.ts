// SPDX-License-Identifier: LicenseRef-Proprietary
// The rail, which says what wants the person and never moves them.
import assert from "node:assert/strict";
import { test } from "vitest";
import type { AttentionKind } from "../../generated/AttentionKind.ts";
import type { AttentionRow } from "../../generated/AttentionRow.ts";
import type { AdviceView } from "../../generated/AdviceView.ts";
import type { AttentionView } from "../../generated/AttentionView.ts";
import { rail } from "../src/screens/rail.ts";
import { S, fill } from "../src/strings.ts";
import { byTag, textOf, walk } from "./tree.ts";

const row = (
  kind: AttentionKind,
  card: number,
  group: number,
  what = "card work",
): AttentionRow => ({
  kind,
  card,
  rule: "ATTN-question",
  what,
  unblocks: 0,
  group,
});

const view = (rows: AttentionRow[], working = 0): AttentionView => ({ rows, working, more: 0 });

test("a quiet rail says what the work is doing", () => {
  assert.equal(textOf(rail(view([], 6))), fill(S.rail.quiet.other, { n: 6 }));
  assert.equal(textOf(rail(view([], 1))), fill(S.rail.quiet.one, { n: 1 }));
  assert.equal(textOf(rail(view([], 0))), S.rail.quietNone);
});

test("one thing that wants the person says how many it is and what it wants", () => {
  const line = textOf(rail(view([row("yes-to-work", 4, 4)], 3)));
  assert.equal(
    line,
    [fill(S.rail.needs.one, { n: 1 }), "card work", S.rail.kind["yes-to-work"]].join(""),
  );
});

test("a fan-out arrives as one thing, whatever its number of parts", () => {
  const parts = [row("yes-to-action", 7, 2), row("yes-to-work", 8, 2), row("yes-to-work", 9, 2)];
  const line = textOf(rail(view(parts, 0)));
  assert.ok(line.includes(fill(S.rail.needs.other, { n: 3 })), line);
});

test("a row of another group is not counted into the top group's line", () => {
  const line = textOf(rail(view([row("yes-to-work", 4, 4), row("do-the-work", 9, 9)], 0)));
  assert.ok(line.includes(fill(S.rail.needs.one, { n: 1 })), line);
});

test("the rail is one line and carries no link, no button and no handler", () => {
  const node = rail(view([row("yes-to-action", 4, 4)], 2));
  assert.equal(byTag(node, "a").length, 0);
  assert.equal(byTag(node, "button").length, 0);
  assert.equal(byTag(node, "input").length, 0);
  assert.equal(walk(node).filter((at) => Object.keys(at.on).length > 0).length, 0);
});

test("the rail is announced without taking the keyboard", () => {
  const node = rail(view([row("yes-to-action", 4, 4)]));
  assert.equal(node.attrs["aria-live"], "polite");
  assert.equal(node.attrs.tabIndex, undefined);
});

test("the dealer's line names the top card and its one move", () => {
  const advice: AdviceView = {
    rows: [
      {
        order: 0,
        card: 7,
        what: "call the venue",
        action: "promise",
        rule: "ATTN-answer",
        tie: { start: 0, end: 1 },
      },
    ],
  };
  const line = textOf(rail(view([], 0), advice));
  assert.ok(line.includes("call the venue"), line);
  assert.ok(line.includes(S.card.move.promise), line);
  assert.equal(byTag(rail(view([], 0), advice), "a").length, 0);
});

test("the dealer's line says what a card with no move waits on", () => {
  const advice: AdviceView = {
    rows: [
      {
        order: 1,
        card: 8,
        what: "book the room",
        rule: "ATTN-wait-expired",
        wait: { on: "person", what: "ada@example.invalid", until: "2027-01-02T03:04:05Z" },
        tie: { start: 1, end: 2 },
      },
    ],
  };
  const line = textOf(rail(view([], 0), advice));
  assert.ok(line.includes("book the room"), line);
  assert.ok(line.includes("ada@example.invalid"), line);
});

test("the kind of thing is always one of the catalog's words", () => {
  const kinds: AttentionKind[] = ["yes-to-action", "yes-to-work", "yes-to-terms", "do-the-work"];
  for (const kind of kinds) {
    assert.equal(typeof S.rail.kind[kind], "string");
    assert.ok(textOf(rail(view([row(kind, 1, 1)]))).includes(S.rail.kind[kind]));
  }
});
