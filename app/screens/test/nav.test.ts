// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { nav } from "../src/screens/nav.ts";
import { S } from "../src/strings.ts";
import { byTag, textOf } from "./tree.ts";

const links = (at: Parameters<typeof nav>[0]) =>
  byTag(nav(at), "a").map((a) => [textOf(a), a.attrs.href, a.attrs["aria-current"]]);

test("the nav links to every screen there is, by name", () => {
  assert.deepEqual(links({ kind: "card", number: 5 }), [
    [S.nav.home, "#home", undefined],
    [S.nav.inbox, "#inbox", undefined],
    [S.nav.list, "#cards", undefined],
    [S.nav.status, "#status", undefined],
    [S.nav.new, "#new", undefined],
    [S.nav.roster, "#roster", undefined],
    [S.nav.settings, "#settings", undefined],
    [S.nav.help, "#help", undefined],
  ]);
});

test("the nav marks the link of the screen in view as the current page", () => {
  assert.deepEqual(
    links({ kind: "home" }).map((l) => l[2]),
    ["page", undefined, undefined, undefined, undefined, undefined, undefined, undefined],
  );
  assert.deepEqual(
    links({ kind: "list" }).map((l) => l[2]),
    [undefined, undefined, "page", undefined, undefined, undefined, undefined, undefined],
  );
  assert.deepEqual(
    links({ kind: "status" }).map((l) => l[2]),
    [undefined, undefined, undefined, "page", undefined, undefined, undefined, undefined],
  );
  assert.deepEqual(
    links({ kind: "new" }).map((l) => l[2]),
    [undefined, undefined, undefined, undefined, "page", undefined, undefined, undefined],
  );
  assert.deepEqual(
    links({ kind: "settings" }).map((l) => l[2]),
    [undefined, undefined, undefined, undefined, undefined, undefined, "page", undefined],
  );
  assert.deepEqual(
    links({ kind: "help" }).map((l) => l[2]),
    [undefined, undefined, undefined, undefined, undefined, undefined, undefined, "page"],
  );
});
