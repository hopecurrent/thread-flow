// SPDX-License-Identifier: LicenseRef-Proprietary
// The fan-out a card maker suggests, on the draft's screen: read
// only, one row a part, and a collision named on both rows that share it.
import assert from "node:assert/strict";
import { test } from "vitest";
import { card } from "../src/screens/card.ts";
import { fill, S } from "../src/strings.ts";
import { byTag, textOf, walk } from "./tree.ts";
import { cardDraftParts, cardDraftPlain, cardParts } from "./views.ts";

const send = () => {};
const drawn = card(cardDraftParts, send, "key-1");
const section = byTag(drawn, "section").find((node) => node.attrs.class === "parts");
assert.ok(section, "the draft shows its fan-out");
const rows = byTag(section, "li");

test("the fan-out shows one row for each part, in the order to start them", () => {
  const parts = cardDraftParts.draft?.parts ?? [];
  assert.equal(parts.length, 3);
  assert.equal(rows.length, 3);
  assert.deepEqual(
    rows.map((row) => textOf(byTag(row, "strong")[0]!)),
    parts.map((part) => part.what),
  );
});

test("the heading counts the parts", () => {
  assert.ok(textOf(section).includes(fill(S.draft.partsCount.other, { n: 3 })));
});

test("a row says its doer, what it touches and what it waits on", () => {
  const [, second] = rows;
  const row = textOf(second!);
  assert.ok(row.includes(fill(S.draft.partDoer, { who: "Rowan" })), row);
  assert.ok(
    row.includes(
      fill(S.draft.partClaim, { paths: "crates/program/src/http.rs, crates/core/src/protocol.rs" }),
    ),
    row,
  );
  assert.ok(row.includes(fill(S.draft.partWaits, { parts: "1" })), row);
});

test("both rows that claim one path name the collision and are marked", () => {
  const parts = cardDraftParts.draft?.parts ?? [];
  const collided = parts.flatMap((part, at) => (part.conflict.length > 0 ? [at] : []));
  assert.deepEqual(collided, [1, 2]);
  for (const at of collided) {
    const row = rows[at]!;
    assert.equal(row.attrs.class, "part-conflicts");
    assert.ok(
      textOf(row).includes(fill(S.draft.partConflict, { paths: "crates/core/src/protocol.rs" })),
    );
  }
  assert.equal(rows[0]!.attrs.class, "part");
});

test("a part with no collision says nothing about one", () => {
  assert.equal(byTag(rows[0]!, "p").filter((p) => p.attrs.class === "conflict").length, 0);
});

test("the fan-out is read only until the person agrees it", () => {
  assert.equal(byTag(section, "a").length, 0);
  assert.equal(byTag(section, "button").length, 0);
  assert.equal(byTag(section, "input").length, 0);
  assert.equal(byTag(section, "textarea").length, 0);
  assert.equal(walk(section).filter((at) => Object.keys(at.on).length > 0).length, 0);
});

test("a draft with no fan-out says so, and shows no list", () => {
  const quiet = card(cardDraftPlain, send, "key-2");
  const block = byTag(quiet, "section").find((node) => node.attrs.class === "parts");
  assert.ok(block);
  assert.equal(byTag(block, "ol").length, 0);
  assert.equal(byTag(block, "li").length, 0);
  assert.equal(textOf(block), S.draft.parts + S.draft.partNone);
});

test("every word the fan-out shows comes from the catalog", () => {
  const shown = walk(section)
    .flatMap((node) => node.children)
    .filter((child): child is string => typeof child === "string");
  for (const word of shown) {
    if (word.trim() === "" || word === ", ") continue;
    const known = [
      S.draft.parts,
      fill(S.draft.partsCount.other, { n: 3 }),
      S.draft.partClaim.slice(0, S.draft.partClaim.indexOf("{")),
      S.draft.partWaits.slice(0, S.draft.partWaits.indexOf("{")),
      S.draft.partDoer.slice(0, S.draft.partDoer.indexOf("{")),
      S.draft.partConflict.slice(0, S.draft.partConflict.indexOf("{")),
      ...(cardDraftParts.draft?.parts ?? []).flatMap((part) => [
        part.what,
        part.doer ?? "",
        ...part.claims,
      ]),
    ];
    assert.ok(
      known.some((piece) => piece !== "" && word.includes(piece)),
      `"${word}" is in the catalog`,
    );
  }
});

// ------------------------------------------------------------ the rollup

test("a card that broke into parts shows them, the done count and each state", () => {
  const drawn = card(cardParts, () => {}, "key-3");
  const block = byTag(drawn, "section").find((node) => node.attrs.class === "rollup");
  assert.ok(block, "the parent shows its parts");
  const rows = byTag(block, "li");
  assert.equal(rows.length, cardParts.parts.length);
  assert.deepEqual(
    byTag(block, "a").map((link) => link.attrs.href),
    cardParts.parts.map((part) => `#card/${part.number}`),
  );
  assert.ok(textOf(block).includes(fill(S.card.partsDone.other, { n: 1, all: 3 })));
  for (const [at, part] of cardParts.parts.entries()) {
    assert.ok(textOf(rows[at]!).includes(S.state[part.state]));
    assert.equal(rows[at]!.attrs.class, part.state);
  }
});

test("a card with no parts shows no rollup", () => {
  const drawn = card(cardDraftPlain, () => {}, "key-4");
  assert.equal(byTag(drawn, "section").filter((node) => node.attrs.class === "rollup").length, 0);
});
