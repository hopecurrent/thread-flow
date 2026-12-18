// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import type { ErrorKind } from "../../generated/ErrorKind.ts";
import { broke, failed, locked, lost, notTaken } from "../src/failed.ts";
import { S } from "../src/strings.ts";
import type { VNode } from "../src/h.ts";
import { byTag, textOf } from "./tree.ts";

const KINDS: ErrorKind[] = [
  "bad-intent",
  "bad-text",
  "no-such-card",
  "refused",
  "broken-store",
  "no-such-ask",
  "no-model",
  "no-character",
  "settings-failed",
  "mail-failed",
  "no-such-weave",
  "explain-failed",
  "draft-failed",
  "draft-unfinished",
];

const plainWords = (node: VNode): string => textOf(byTag(node, "p")[0]!);

test("each kind of failure is told first in the catalog's own words for it", () => {
  const told = KINDS.map((error) => plainWords(failed({ error, text: "the reason" })));
  assert.deepEqual(
    told,
    KINDS.map((error) => S.failed[error]),
  );
  assert.equal(new Set(told).size, KINDS.length);
});

test("the core's reason follows behind a control that opens it, closed at first", () => {
  const node = failed({ error: "refused", text: "the change conflicts in notes/a.md" });
  const details = byTag(node, "details");
  assert.equal(details.length, 1);
  assert.equal(details[0]!.attrs.open, undefined);
  const summary = byTag(details[0]!, "summary")[0]!;
  assert.equal(textOf(summary), S.failed.more);
  assert.equal(summary.attrs.id, "alert-more");
  assert.equal(textOf(byTag(details[0]!, "p")[0]!), "the change conflicts in notes/a.md");
});

test("a failure with no reason has no control to open", () => {
  for (const text of ["", "  \n"]) {
    const node = failed({ error: "refused", text });
    assert.equal(byTag(node, "details").length, 0);
    assert.equal(textOf(node), S.failed.refused);
  }
});

test("a core that cannot be reached is told as not answering", () => {
  assert.equal(textOf(lost()), S.failed.lost);
});

test("an intent the core did not take is told as not taken", () => {
  assert.equal(textOf(notTaken()), S.failed["not-taken"]);
});

test("a page the core does not admit is told so in the catalog's words", () => {
  assert.equal(textOf(locked()), S.failed.locked);
});

test("the door's words are their own, not those of a core that is away", () => {
  assert.notEqual(S.failed.locked, S.failed.lost);
  assert.notEqual(S.failed.locked, S.failed["not-taken"]);
});

test("a screen that failed is told in the catalog's words, with what the browser said behind the control", () => {
  const node = broke(new Error("x is not a function"));
  assert.equal(plainWords(node), S.failed.broke);
  assert.equal(textOf(byTag(byTag(node, "details")[0]!, "p")[0]!), "x is not a function");
});

test("a failure that is no Error is told as its text", () => {
  assert.ok(textOf(broke("a bare reason")).includes("a bare reason"));
  assert.ok(textOf(broke(undefined)).includes("undefined"));
});
