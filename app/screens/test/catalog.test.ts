// SPDX-License-Identifier: LicenseRef-Proprietary
// One catalog: every word on a screen comes from strings.json. This file
// wraps every string of the catalog in ⟦…⟧ (it runs in its own process, so no
// other test sees that), draws every recorded view, and looks at each text.
import assert from "node:assert/strict";
import { test } from "vitest";
import { broke, failed, locked, lost, notTaken } from "../src/failed.ts";
import type { VNode } from "../src/h.ts";
import { nav } from "../src/screens/nav.ts";
import { S, when } from "../src/strings.ts";
import { draw, texts } from "./tree.ts";
import { ALL } from "./views.ts";

/** Wraps every string under a catalog node, but not `lang`, which is a language tag. */
function wrap(node: Record<string, unknown>): void {
  for (const [key, value] of Object.entries(node)) {
    if (typeof value === "string") {
      if (key !== "lang") node[key] = `⟦${value}⟧`;
    } else wrap(value as Record<string, unknown>);
  }
}
wrap(S);

/** Every string and number a view holds, as the page would write it. */
function dataOf(value: unknown): string[] {
  if (typeof value === "string") return [value];
  if (typeof value === "number") return [String(value)];
  if (typeof value !== "object" || value === null) return [];
  return Object.values(value).flatMap(dataOf);
}

const wrapped = (text: string): boolean => text.startsWith("⟦") && text.endsWith("⟧");

function assertOneCatalog(root: VNode, data: string[], where: string): void {
  for (const text of texts(root)) {
    assert.ok(wrapped(text) || data.includes(text), `${where}: ${JSON.stringify(text)}`);
  }
}

test("every text on every recorded view is the catalog's or the view's own", () => {
  for (const [name, view] of Object.entries(ALL)) {
    const data = dataOf(view);
    if (view.kind === "card") {
      data.push(when(view.added), ...view.history.map((line) => when(line.at)));
    }
    if (view.kind === "status") data.push(...view.faults.map((fault) => when(fault.at)));
    if (view.kind === "inbox") {
      data.push(...view.threads.map((thread) => when(thread.at)));
      data.push(...view.threads.map((thread) => thread.participants.join(", ")));
    }
    if (view.kind === "thread") {
      data.push(...view.messages.map((message) => when(message.at)));
      data.push(view.participants.join(", "));
      data.push(...view.messages.map((message) => message.to.join(", ")));
    }
    if (view.kind === "weave") {
      data.push(...view.states.flatMap((state) => state.records.map((one) => when(one.since))));
    }
    const root = draw(view);
    assert.ok(texts(root).length > 0, name);
    assertOneCatalog(root, data, name);
  }
});

test("every text in the nav is the catalog's", () => {
  assertOneCatalog(nav({ kind: "list" }), [], "nav");
});

test("every text of a failure is the catalog's", () => {
  assertOneCatalog(failed({ error: "refused", text: "the reason" }), ["the reason"], "failed");
  assertOneCatalog(lost(), [], "lost");
  assertOneCatalog(notTaken(), [], "not taken");
  assertOneCatalog(locked(), [], "locked");
  assertOneCatalog(broke(new Error("x is not a function")), ["x is not a function"], "broke");
});

/**
 * The words a person meets only in the trade, which this product leaves to
 * the code. "Workspace" is the one term kept on
 * purpose: a card really has one.
 */
const JARGON = [
  "manifest",
  "scope",
  "allowlist",
  "declared output",
  "artefact",
  "artifact",
  "payload",
  "invoke",
  "execute",
];

/** Whether `word` stands in `text` as a word of its own, whatever its case. */
function says(text: string, word: string): boolean {
  const at = text.toLowerCase().indexOf(word);
  if (at < 0) return false;
  const before = at === 0 ? " " : (text[at - 1] ?? " ");
  const after = text[at + word.length] ?? " ";
  return !/[a-z0-9]/.test(before) && !/[a-z0-9]/.test(after);
}

/** Every string of a catalog node, by the path that names it. */
function words(node: unknown, at = ""): [string, string][] {
  if (typeof node === "string") return [[at, node]];
  if (typeof node !== "object" || node === null) return [];
  return Object.entries(node).flatMap(([key, value]) =>
    words(value, at === "" ? key : `${at}.${key}`),
  );
}

test("every word of the catalog is a person's word, and no jargon", () => {
  const found: string[] = [];
  for (const [key, text] of words(S)) {
    for (const word of JARGON) {
      if (says(text, word)) found.push(`${key}: ${JSON.stringify(text)} says ${word}`);
    }
  }
  assert.deepEqual(found, []);
});

test("the jargon check catches a word it knows, and leaves a longer word alone", () => {
  assert.ok(says("The scope of the card", "scope"));
  assert.ok(says("scope:", "scope"));
  assert.ok(says("Execute it", "execute"));
  assert.equal(says("a telescope", "scope"), false);
  assert.equal(says("the execution", "execute"), false);
  assert.equal(says("a manifest", "payload"), false);
});

test("the wrapping reaches the page, so the check above is not empty", () => {
  const all = Object.values(ALL).flatMap((view) => texts(draw(view)));
  assert.ok(all.filter(wrapped).length > 50);
});
