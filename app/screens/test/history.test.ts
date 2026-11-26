// SPDX-License-Identifier: LicenseRef-Proprietary
// The card's history: one line for each entry, oldest first, in the
// catalog's words, with the doer events marked.
import assert from "node:assert/strict";
import { test } from "vitest";
import type { CardView } from "../../generated/CardView.ts";
import type { HistoryLine } from "../../generated/HistoryLine.ts";
import { card } from "../src/screens/card.ts";
import { S, when } from "../src/strings.ts";
import { byTag, REQUEST, textOf, times } from "./tree.ts";
import { cardCharacterRunning, cardLinks, cardPerson, checkScreen } from "./views.ts";

const root = (view: CardView) => card(view, () => {}, REQUEST);
const section = (view: CardView) =>
  byTag(root(view), "section").find((s) => textOf(byTag(s, "h2")[0]!) === S.card.history);
const items = (view: CardView) => byTag(byTag(section(view)!, "ol")[0]!, "li");
const line = (event: HistoryLine["event"], doer_event = false): HistoryLine => ({
  at: "2026-11-19T10:00:00Z",
  who: { kind: "person" },
  event,
  doer_event,
});
const withHistory = (history: HistoryLine[], history_more = 0): CardView => ({
  ...cardPerson,
  history,
  history_more,
});

test("the history is an ol under the log, one li for each entry, in the core's order", () => {
  const view = cardCharacterRunning;
  const sections = byTag(root(view), "section").map((s) => textOf(byTag(s, "h2")[0]!));
  assert.ok(sections.indexOf(S.card.history) > sections.indexOf(S.card.log));
  assert.equal(items(view).length, view.history.length);
  assert.equal(textOf(byTag(items(view)[0]!, "span")[0]!), S.person);
});

test("each line says when, who, and what happened in the catalog's words", () => {
  const li = items(withHistory([line({ kind: "promised" })]))[0]!;
  assert.equal(textOf(byTag(li, "time")[0]!), when("2026-11-19T10:00:00Z"));
  assert.deepEqual(byTag(li, "span").map(textOf), [S.person, S.card.event.promised]);
});

test("a line that holds details fills them into the catalog's words", () => {
  const said = (event: HistoryLine["event"]): string =>
    textOf(byTag(items(withHistory([line(event)]))[0]!, "span")[1]!);
  assert.equal(said({ kind: "countered", offer: "by Friday" }), "Offered other terms: by Friday");
  assert.equal(said({ kind: "reported-done", result: "ok" }), "Reported it done: ok");
  assert.equal(
    said({ kind: "handed-over", doer: { kind: "character", name: "Rowan" } }),
    "Handed it over to Rowan",
  );
  assert.equal(
    said({ kind: "handed-over", doer: { kind: "nobody" } }),
    `Handed it over to ${S.nobody}`,
  );
  assert.equal(said({ kind: "priority", priority: 3 }), "Set the priority to 3");
  assert.equal(said({ kind: "priority" }), S.card.event.priorityCleared);
  assert.equal(said({ kind: "spent", ms: 90 }), "Spent 90 ms of model time");
  assert.equal(said({ kind: "linked", other: 2, uses: true }), "Now uses the result of card 2");
  assert.equal(said({ kind: "linked", other: 2, uses: false }), "Linked with card 2 as a part");
});

test("every kind of entry has its words in the catalog", () => {
  const kinds = [
    "drafted",
    "added",
    "asked",
    "promised",
    "declined",
    "accepted-terms",
    "withdrawn",
    "released",
    "accepted",
    "rejected",
    "lapsed",
    "dropped",
    "retitled",
    "brief",
    "needs",
    "scripts",
    "sorted",
  ] as const;
  for (const kind of kinds) {
    const li = items(withHistory([line({ kind })]))[0]!;
    assert.equal(textOf(byTag(li, "span")[1]!), S.card.event[kind], kind);
  }
});

test("doer events are marked, and no other line is", () => {
  const view = withHistory([
    line({ kind: "added" }),
    line({ kind: "declined" }, true),
    line({ kind: "released" }, true),
    line({ kind: "promised" }),
  ]);
  const marked = items(view).map((li) => li.attrs["data-doer-event"] === true);
  assert.deepEqual(marked, [false, true, true, false]);
  assert.equal(times(root(view), S.card.doerEvent), 2);
  const li = items(cardCharacterRunning);
  assert.equal(li.filter((l) => l.attrs["data-doer-event"] === true).length, 3);
});

test("the history says in one line how many earlier entries it leaves out", () => {
  const view = withHistory([line({ kind: "added" })], 1);
  assert.equal(times(root(view), "1 earlier entry not shown"), 1);
  assert.equal(times(root({ ...view, history_more: 7 }), "7 earlier entries not shown"), 1);
});

test("a card with no history shows no history section", () => {
  assert.equal(section(cardLinks), undefined);
  assert.equal(section(withHistory([])), undefined);
});

test("a card with only earlier entries left out still shows the count", () => {
  const view = withHistory([], 3);
  assert.equal(items(view).length, 0);
  assert.equal(times(root(view), "3 earlier entries not shown"), 1);
});

test("the checker refuses a history that drifts from the generated types", () => {
  const bad = (history: unknown) =>
    assert.throws(() => checkScreen({ ...structuredClone(cardPerson), history }));
  bad([{ at: "x", who: { kind: "person" }, event: { kind: "vanished" }, doer_event: false }]);
  bad([{ at: "x", who: { kind: "person" }, event: { kind: "added" } }]);
  bad([{ at: "x", who: { kind: "person" }, event: { kind: "countered" }, doer_event: false }]);
  bad([
    { at: "x", who: { kind: "person" }, event: { kind: "added", extra: 1 }, doer_event: false },
  ]);
  bad("none");
  assert.throws(() => checkScreen({ ...structuredClone(cardPerson), history_more: undefined }));
});
