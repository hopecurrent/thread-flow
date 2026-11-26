// SPDX-License-Identifier: LicenseRef-Proprietary
// What a screen reader is given, for every recorded view.
import assert from "node:assert/strict";
import { test } from "vitest";
import { nav } from "../src/screens/nav.ts";
import { byTag, draw, nameOf, textOf, walk } from "./tree.ts";
import { ALL } from "./views.ts";

const trees = [
  ...Object.entries(ALL).map(([name, view]) => [name, draw(view)] as const),
  ["nav", nav({ kind: "list" })] as const,
];

test("every button, link, input and textarea has a name", () => {
  for (const [file, root] of trees) {
    for (const node of byTag(root, "button", "a", "input", "textarea")) {
      assert.notEqual(nameOf(root, node).trim(), "", `${file}: ${node.tag} ${node.attrs.id}`);
    }
  }
});

test("the names of the buttons on one screen are all different", () => {
  for (const [file, root] of trees) {
    const names = byTag(root, "button").map((b) => nameOf(root, b));
    assert.equal(new Set(names).size, names.length, file);
  }
});

test("a control's name holds the label a person sees on it", () => {
  for (const [file, root] of trees) {
    for (const node of byTag(root, "button", "a")) {
      assert.ok(nameOf(root, node).includes(textOf(node)), `${file}: ${node.attrs.id}`);
    }
  }
});

test("every id on a screen is used once, and every label and description points at one", () => {
  for (const [file, root] of trees) {
    const ids = walk(root).flatMap((n) => (typeof n.attrs.id === "string" ? [n.attrs.id] : []));
    assert.equal(new Set(ids).size, ids.length, file);
    for (const node of walk(root)) {
      for (const name of ["for", "aria-describedby"]) {
        const target = node.attrs[name];
        if (target !== undefined) assert.ok(ids.includes(String(target)), `${file}: ${name}`);
      }
    }
  }
});

test("every control has an id, so its text and the focus outlive a view drawn again", () => {
  for (const [file, root] of trees) {
    for (const node of byTag(root, "button", "a", "input", "textarea")) {
      assert.equal(typeof node.attrs.id, "string", `${file}: ${node.tag} ${textOf(node)}`);
    }
  }
});

test("links are anchors with an href, and every button says its type", () => {
  for (const [file, root] of trees) {
    for (const a of byTag(root, "a")) assert.match(String(a.attrs.href), /^#/, file);
    for (const b of byTag(root, "button")) {
      assert.ok(b.attrs.type === "button" || b.attrs.type === "submit", file);
    }
  }
});

test("a button outside a form acts on a click, and a form acts on its submit", () => {
  for (const [file, root] of trees) {
    for (const b of byTag(root, "button")) {
      if (b.attrs.type === "button") assert.ok(b.on.click, file);
    }
    for (const form of byTag(root, "form")) {
      assert.ok(form.on.submit, file);
      assert.equal(byTag(form, "button").filter((b) => b.attrs.type === "submit").length, 1, file);
    }
  }
});

test("no screen has more than one h1", () => {
  for (const [file, root] of trees) assert.ok(byTag(root, "h1").length <= 1, file);
});

test("nothing acts on hover, a double click or a drag", () => {
  const allowed = new Set(["click", "submit", "change"]);
  for (const [file, root] of trees) {
    for (const node of walk(root)) {
      for (const type of Object.keys(node.on)) assert.ok(allowed.has(type), `${file}: ${type}`);
    }
  }
});
