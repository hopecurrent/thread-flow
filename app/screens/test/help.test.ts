// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { help } from "../src/screens/help.ts";
import { S } from "../src/strings.ts";
import { byTag, textOf, times } from "./tree.ts";
import { helpModel, helpNoModel } from "./views.ts";

const root = help(helpModel);

test("the help has one h1 and a short section for each of its seven subjects", () => {
  assert.deepEqual(byTag(root, "h1").map(textOf), [S.help.heading]);
  assert.deepEqual(byTag(root, "h2").map(textOf), [
    S.help.card.heading,
    S.help.start.heading,
    S.help.character.heading,
    S.help.limits.heading,
    S.help.model.heading,
    S.help.keys.heading,
    S.help.version.heading,
  ]);
});

test("the permissions table has one row for each kind the view holds, in the catalog's words", () => {
  const rows = byTag(byTag(root, "tbody")[0]!, "tr");
  assert.deepEqual(
    rows.map((tr) => tr.children.map((cell) => (typeof cell === "string" ? cell : textOf(cell)))),
    helpModel.permissions.map((row) => [S.kind[row.action], S.permission[row.permission]]),
  );
});

test("the permissions table names its columns and its rows", () => {
  assert.equal(byTag(root, "caption").length, 1);
  assert.deepEqual(
    byTag(byTag(root, "thead")[0]!, "th").map((th) => th.attrs.scope),
    ["col", "col"],
  );
  for (const tr of byTag(byTag(root, "tbody")[0]!, "tr")) {
    assert.equal(byTag(tr, "th")[0]!.attrs.scope, "row");
  }
});

test("every kind of action and every setting has its own words", () => {
  assert.equal(new Set(Object.values(S.kind)).size, 10);
  assert.equal(new Set(Object.values(S.permission)).size, 3);
});

test("the limits name the core's largest text", () => {
  assert.equal(times(root, "The work of a card, or a result, holds 1000 bytes at most."), 1);
});

test("the limits name how many characters work at once", () => {
  assert.equal(times(root, "2 characters work at a time."), 1);
  assert.equal(times(help(helpNoModel), "1 character works at a time."), 1);
});

test("the help names the model in use", () => {
  assert.equal(times(root, "The characters use the model practice."), 1);
  assert.equal(times(root, S.help.model.none), 0);
});

test("with no model, the help says none is set", () => {
  assert.equal(times(help(helpNoModel), S.help.model.none), 1);
});

test("the help tells the keys", () => {
  for (const line of [S.help.keys.list, S.help.keys.open, S.help.keys.back]) {
    assert.equal(times(root, line), 1);
  }
});

test("the help names the version", () => {
  assert.equal(times(root, "Thread Flow 0.1.0"), 1);
});
