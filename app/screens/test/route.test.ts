// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import type { ViewRef } from "../../generated/ViewRef.ts";
import { shows, toFragment, toRef } from "../src/route.ts";
import { ALL, cardPerson, helpModel, listEmpty, newModel, weaveViewFixture } from "./views.ts";

const REFS: ViewRef[] = [
  { kind: "home" },
  { kind: "list" },
  { kind: "new" },
  { kind: "help" },
  { kind: "roster" },
  { kind: "card", number: 0 },
  { kind: "card", number: 5 },
  { kind: "card", number: Number.MAX_SAFE_INTEGER },
  { kind: "inbox" },
  { kind: "thread", account: "work", id: "bridge" },
  { kind: "weave", id: "tallier" },
];

test("every screen's fragment names that screen again", () => {
  for (const ref of REFS) assert.deepEqual(toRef(toFragment(ref)), ref);
});

test("the fragments name each screen again", () => {
  assert.deepEqual(REFS.map(toFragment), [
    "#home",
    "#cards",
    "#new",
    "#help",
    "#roster",
    "#card/0",
    "#card/5",
    "#card/9007199254740991",
    "#inbox",
    "#thread/work/bridge",
    "#weave/tallier",
  ]);
});

test("an empty fragment is the home screen", () => {
  assert.deepEqual(toRef(""), { kind: "home" });
  assert.deepEqual(toRef("#"), { kind: "home" });
});

test("a malformed fragment falls back to the home screen", () => {
  const malformed = [
    "#card",
    "#card/",
    "#card/abc",
    "#card/-1",
    "#card/1.5",
    "#card/1e3",
    "#card/007",
    "#card/5/6",
    "#card/ 5",
    "#card/9007199254740993",
    "#cards/5",
    "#New",
    "#help/",
    "#thread",
    "#thread/",
    "#thread/work",
    "#thread/work/",
    "#weave",
    "#weave/",
    "new",
    "#nothing",
  ];
  for (const fragment of malformed) assert.deepEqual(toRef(fragment), { kind: "home" }, fragment);
});

test("a view shows on the screen of its own kind", () => {
  assert.ok(shows({ kind: "home" }, listEmpty));
  assert.ok(shows({ kind: "list" }, listEmpty));
  assert.ok(shows({ kind: "new" }, newModel));
  assert.ok(shows({ kind: "help" }, helpModel));
  assert.ok(shows({ kind: "roster" }, ALL.roster!));
  const inbox = ALL.inbox!;
  const thread = ALL.thread!;
  assert.ok(shows({ kind: "inbox" }, inbox));
  assert.ok(shows({ kind: "thread", account: "work", id: "bridge" }, thread));
  assert.ok(shows({ kind: "card", number: cardPerson.number }, cardPerson));
});

test("a view does not show on another screen", () => {
  assert.ok(!shows({ kind: "thread", account: "work", id: "other" }, ALL.thread!));
  assert.ok(!shows({ kind: "list" }, newModel));
  assert.ok(!shows({ kind: "new" }, listEmpty));
  assert.ok(!shows({ kind: "card", number: 8 }, listEmpty));
  assert.ok(!shows({ kind: "list" }, cardPerson));
});

// `WEAVE-view`: the view of one weave is asked for by the weave's id.
test("a weave's view shows on its own weave's screen and on no other", () => {
  assert.ok(shows({ kind: "weave", id: weaveViewFixture.id }, weaveViewFixture));
  assert.ok(!shows({ kind: "weave", id: "other" }, weaveViewFixture));
  assert.ok(!shows({ kind: "settings" }, weaveViewFixture));
});

test("a card's view does not show on another card's screen", () => {
  assert.ok(!shows({ kind: "card", number: cardPerson.number + 1 }, cardPerson));
});

test("a view that is not a screen shows nowhere", () => {
  assert.ok(!shows({ kind: "list" }, { kind: "changed" }));
});
