// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { coreOf, CORE_URL, tokenOf } from "../src/names.ts";

test("a page a core serves speaks to its own origin, on any port", () => {
  assert.equal(coreOf("1421"), "");
  assert.equal(coreOf("1422"), "");
  assert.equal(coreOf("1500"), "");
});

test("a page from Vite's port speaks to the core's address", () => {
  assert.equal(coreOf("1420"), CORE_URL);
});

test("a page with no port, as in the Tauri window, speaks to the core's address", () => {
  assert.equal(coreOf(""), "http://127.0.0.1:1421");
});

test("a fragment that hands over a token gives that token", () => {
  assert.equal(tokenOf("#token=3f9a-b2"), "3f9a-b2");
});

test("a token is taken whole, whatever signs it holds", () => {
  assert.equal(tokenOf("#token=a=b/c#d"), "a=b/c#d");
});

test("an empty token is no token", () => {
  assert.equal(tokenOf("#token="), null);
});

test("another fragment, or none, holds no token", () => {
  for (const fragment of ["", "#", "#list", "#new", "#help", "#token", "token=abc", "#Token=abc"]) {
    assert.equal(tokenOf(fragment), null, fragment);
  }
});

test("a card's fragment holds no token", () => {
  assert.equal(tokenOf("#card/5"), null);
  assert.equal(tokenOf("#card/5#token=abc"), null);
});
