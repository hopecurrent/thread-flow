// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { onKey, type Press, type Where } from "../src/keys.ts";

const press = (key: string, more: Partial<Press> = {}): Press => ({
  key,
  modified: false,
  repeat: false,
  ...more,
});
const onList = (at: number | null, cards: number[] = [5, 8, 9]): Where => ({
  screen: "list",
  focus: "other",
  cards,
  at,
});
const on = (screen: Where["screen"], focus: Where["focus"] = "other"): Where => ({
  screen,
  focus,
  cards: [],
  at: null,
});
const NOTHING = { do: "nothing" };

test("on the list, ArrowDown with no card in focus goes to the first", () => {
  assert.deepEqual(onKey(press("ArrowDown"), onList(null)), { do: "focus", index: 0 });
});

test("on the list, ArrowDown goes to the next card", () => {
  assert.deepEqual(onKey(press("ArrowDown"), onList(0)), { do: "focus", index: 1 });
});

test("on the list, ArrowDown on the last card does nothing", () => {
  assert.deepEqual(onKey(press("ArrowDown"), onList(2)), NOTHING);
});

test("on the list, ArrowUp goes to the card before", () => {
  assert.deepEqual(onKey(press("ArrowUp"), onList(2)), { do: "focus", index: 1 });
});

test("on the list, ArrowUp on the first card does nothing", () => {
  assert.deepEqual(onKey(press("ArrowUp"), onList(0)), NOTHING);
});

test("on the list, ArrowUp with no card in focus goes to the last", () => {
  assert.deepEqual(onKey(press("ArrowUp"), onList(null)), { do: "focus", index: 2 });
});

test("on an empty list, the arrows do nothing", () => {
  for (const key of ["ArrowDown", "ArrowUp", "ArrowRight", "Enter"]) {
    assert.deepEqual(onKey(press(key), onList(null, [])), NOTHING, key);
  }
});

test("on the list, ArrowRight opens the card in focus", () => {
  assert.deepEqual(onKey(press("ArrowRight"), onList(1)), { do: "open", number: 8 });
});

test("on the list, Enter opens the card in focus", () => {
  assert.deepEqual(onKey(press("Enter"), onList(2)), { do: "open", number: 9 });
});

test("on the list, ArrowRight and Enter with no card in focus do nothing", () => {
  assert.deepEqual(onKey(press("ArrowRight"), onList(null)), NOTHING);
  assert.deepEqual(onKey(press("Enter"), onList(null)), NOTHING);
});

test("on the list, ArrowLeft does nothing", () => {
  assert.deepEqual(onKey(press("ArrowLeft"), onList(1)), NOTHING);
});

test("on the card, the new card and the help, ArrowLeft goes back to the list", () => {
  for (const screen of ["card", "new", "help"] as const) {
    assert.deepEqual(onKey(press("ArrowLeft"), on(screen)), { do: "back" }, screen);
  }
});

test("on the card, the new card and the help, the other keys do nothing", () => {
  for (const screen of ["card", "new", "help"] as const) {
    for (const key of ["ArrowDown", "ArrowUp", "ArrowRight", "Enter", " ", "a"]) {
      assert.deepEqual(onKey(press(key), on(screen)), NOTHING, `${screen} ${key}`);
    }
  }
});

test("no key acts while the person types in a textarea", () => {
  for (const screen of ["card", "new"] as const) {
    for (const key of ["ArrowLeft", "ArrowDown", "ArrowUp", "ArrowRight", "Enter"]) {
      assert.deepEqual(onKey(press(key), on(screen, "textarea")), NOTHING, `${screen} ${key}`);
    }
  }
});

test("a held Enter in a textarea is left alone, so it still writes lines", () => {
  assert.deepEqual(onKey(press("Enter", { repeat: true }), on("new", "textarea")), NOTHING);
});

test("ArrowLeft does not leave the screen while the focus is in an input", () => {
  assert.deepEqual(onKey(press("ArrowLeft"), on("new", "input")), NOTHING);
});

test("a key with Alt, Control, Meta or Shift held is the system's", () => {
  assert.deepEqual(onKey(press("ArrowLeft", { modified: true }), on("card")), NOTHING);
  assert.deepEqual(onKey(press("ArrowDown", { modified: true }), onList(0)), NOTHING);
});

test("a held Enter or Space is swallowed, so no button is pressed twice", () => {
  for (const key of ["Enter", " "]) {
    for (const where of [on("card"), on("new", "input"), onList(1)]) {
      assert.deepEqual(onKey(press(key, { repeat: true }), where), { do: "swallow" }, key);
    }
  }
});

test("a held arrow keeps moving along the list", () => {
  assert.deepEqual(onKey(press("ArrowDown", { repeat: true }), onList(0)), {
    do: "focus",
    index: 1,
  });
});

// ------------------------------------------------------- the home screen

const onHome = (cards: number[] = [7]): Where => ({
  screen: "home",
  focus: "other",
  cards,
  at: null,
});

test("on the home screen, Enter opens the card on show", () => {
  assert.deepEqual(onKey(press("Enter"), onHome()), { do: "open", number: 7 });
});

test("on the home screen with nothing to show, Enter does nothing", () => {
  assert.deepEqual(onKey(press("Enter"), onHome([])), NOTHING);
});

test("on the home screen, Up and down on no card do nothing", () => {
  for (const key of ["ArrowDown", "ArrowLeft"]) {
    assert.deepEqual(onKey(press(key), onHome([])), NOTHING, key);
  }
  assert.deepEqual(onKey(press("ArrowUp"), onHome()), NOTHING);
});

test("Enter on a button is the button's, so the key never presses it twice", () => {
  assert.deepEqual(onKey(press("Enter"), { ...onHome(), focus: "button" }), NOTHING);
  assert.deepEqual(onKey(press("Enter"), { ...onList(null), focus: "button" }), NOTHING);
});

test("on the home screen, ArrowDown presses Later and ArrowLeft the cards", () => {
  assert.deepEqual(onKey(press("ArrowDown"), onHome([7])), {
    do: "press",
    id: "home-later-7",
    card: 7,
  });
  assert.deepEqual(onKey(press("ArrowLeft"), onHome([7])), {
    do: "press",
    id: "home-back-7",
    card: 7,
  });
  assert.deepEqual(onKey(press("ArrowRight"), onHome([7])), {
    do: "press",
    id: "home-accept-7",
    card: 7,
  });
});
