// SPDX-License-Identifier: LicenseRef-Proprietary
// What a model wrote, read as the Markdown the models write: each mark becomes
// a node, nothing becomes markup the text did not ask for, and plain text
// stays as it was written.
import assert from "node:assert/strict";
import fc from "fast-check";
import { test } from "vitest";
import type { VNode } from "../src/h.ts";
import { blocks, inline, prose } from "../src/prose.ts";
import { textOf } from "./tree.ts";

/** A tree as tags and text, so a case reads as what it draws. */
function shape(node: VNode | string): unknown {
  if (typeof node === "string") return node;
  return { [node.tag]: node.children.map(shape) };
}

const drawn = (text: string) => blocks(text).map(shape);

test.each([
  ["a line", "plain words", [{ p: ["plain words"] }]],
  ["bold", "**bold** words", [{ p: [{ strong: ["bold"] }, " words"] }]],
  ["bold by underscores", "__bold__", [{ p: [{ strong: ["bold"] }] }]],
  ["italics", "an *aside* here", [{ p: ["an ", { em: ["aside"] }, " here"] }]],
  ["italics by underscores", "an _aside_", [{ p: ["an ", { em: ["aside"] }] }]],
  ["code in a line", "run `cargo test` now", [{ p: ["run ", { code: ["cargo test"] }, " now"] }]],
  ["bold inside code stays", "`**x**`", [{ p: [{ code: ["**x**"] }] }]],
  ["a snake_case word", "a snake_case_name", [{ p: ["a snake_case_name"] }]],
  [
    "a link shows its address",
    "[the spec](https://x.test/s)",
    [{ p: ["the spec", " (https://x.test/s)"] }],
  ],
  ["a heading under the page's own", "# Title", [{ h3: ["Title"] }]],
  ["a deep heading stops at h6", "#### Deep", [{ h6: ["Deep"] }]],
  ["a rule", "---", [{ hr: [] }]],
  ["a bulleted list", "- one\n- two", [{ ul: [{ li: ["one"] }, { li: ["two"] }] }]],
  ["a numbered list", "1. one\n2. two", [{ ol: [{ li: ["one"] }, { li: ["two"] }] }]],
  ["a quote", "> said", [{ blockquote: [{ p: ["said"] }] }]],
  ["a fence", "```\nlet a = 1;\n```", [{ pre: [{ code: ["let a = 1;"] }] }]],
  ["an unclosed fence runs to the end", "```\nlet a;", [{ pre: [{ code: ["let a;"] }] }]],
  ["lines in a paragraph keep their breaks", "one\ntwo", [{ p: ["one", { br: [] }, "two"] }]],
  ["a blank line parts paragraphs", "one\n\ntwo", [{ p: ["one"] }, { p: ["two"] }]],
  ["a bold line alone is not a bullet", "**Needs:**", [{ p: [{ strong: ["Needs:"] }] }]],
  [
    "a table",
    "| a | b |\n|---|---|\n| 1 | **2** |",
    [
      {
        table: [
          { thead: [{ tr: [{ th: ["a"] }, { th: ["b"] }] }] },
          { tbody: [{ tr: [{ td: ["1"] }, { td: [{ strong: ["2"] }] }] }] },
        ],
      },
    ],
  ],
  ["bars with no rule under them are words", "| a | b |", [{ p: ["| a | b |"] }]],
  ["markup in the text stays text", "<b>hi</b>", [{ p: ["<b>hi</b>"] }]],
])("%s", (_name, text, expected) => {
  assert.deepEqual(drawn(text), expected);
});

test("prose is one block of words", () => {
  assert.deepEqual(shape(prose("hi")), { div: [{ p: ["hi"] }] });
  assert.equal(prose("hi").attrs.class, "prose");
});

test("reading never throws, whatever was written", () => {
  fc.assert(
    fc.property(fc.string({ unit: "grapheme", maxLength: 400 }), (text) => {
      blocks(text);
    }),
  );
});

test("text with no marks reads back as itself", () => {
  const plainChar = fc.constantFrom(..."abcdefghij klmnop,.!?");
  fc.assert(
    fc.property(fc.array(plainChar, { minLength: 1, maxLength: 80 }), (chars) => {
      const text = chars.join("");
      fc.pre(text.trim() !== "");
      assert.deepEqual(inline(text), [text]);
    }),
  );
});

test("every word written is on the page", () => {
  const text = "**Project:** thread-flow\n\n| path | what |\n|---|---|\n| `crates/` | the core |";
  const page = textOf(prose(text));
  for (const word of ["Project:", "thread-flow", "path", "what", "crates/", "the core"]) {
    assert.ok(page.includes(word), word);
  }
});
