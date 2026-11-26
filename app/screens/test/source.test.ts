// SPDX-License-Identifier: LicenseRef-Proprietary
// A scan of the source for what the screens must not hold. It reads text, not
// meaning, so it has limits: it sees a literal with a space before a letter
// (a phrase), not a single word, nor a phrase put together from pieces, and it
// sees a banned name only where it is written out.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { test } from "vitest";
import { fileURLToPath } from "node:url";

const SRC = fileURLToPath(new URL("../src", import.meta.url));
const files = readdirSync(SRC, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile())
  .map((entry) => {
    const path = join(entry.parentPath, entry.name);
    return { name: relative(SRC, path).replaceAll(sep, "/"), text: readFileSync(path, "utf8") };
  });
const code = files.filter((file) => file.name.endsWith(".ts"));
const read = (name: string): string => readFileSync(join(SRC, name), "utf8");

/** The code with its comments taken out. */
const bare = (text: string): string =>
  text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|\s)\/\/.*$/gm, "$1");

/** The string literals that hold a phrase: a space and then a letter. */
function phrases(text: string): string[] {
  const literal = /"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`/g;
  return (bare(text).match(literal) ?? []).filter((found) => /\s[A-Za-z]/.test(found));
}

test("the scan finds a phrase in a literal, and not in a comment or a single word", () => {
  assert.deepEqual(phrases('const a = "Add the card"; // not this one\n'), ['"Add the card"']);
  assert.deepEqual(phrases("const a = `${n} more`;"), ["`${n} more`"]);
  assert.deepEqual(phrases('/* nor "this one" */ const a = "button";'), []);
});

test("the source is there to scan", () => {
  for (const name of ["main.ts", "h.ts", "screens/card.ts", "screen.css", "strings.json"]) {
    assert.ok(
      files.some((file) => file.name === name),
      name,
    );
  }
});

test("no source file but the catalog's and the names' holds a phrase in a literal", () => {
  for (const file of code) {
    if (file.name === "strings.ts" || file.name === "names.ts") continue;
    assert.deepEqual(phrases(file.text), [], file.name);
  }
});

test("no source file uses a timer, the browser's stores or a cookie", () => {
  const banned = ["setTimeout", "setInterval", "localStorage", "sessionStorage", "document.cookie"];
  for (const file of files) {
    for (const word of [...banned, "requestAnimationFrame", "indexedDB"]) {
      assert.ok(!file.text.includes(word), `${file.name}: ${word}`);
    }
  }
});

test("no source file but the names' holds an address", () => {
  for (const file of files) {
    if (file.name === "names.ts") continue;
    assert.ok(!/https?:\/\/|wss?:\/\/|url\(|@import/.test(file.text), file.name);
  }
});

test("only the HTTP carrier fetches or opens a stream, and only main hands it the real ones", () => {
  for (const file of code) {
    if (file.name === "http.ts" || file.name === "main.ts") continue;
    const found = /\bfetch\b|EventSource|XMLHttpRequest|WebSocket|sendBeacon/.test(bare(file.text));
    assert.ok(!found, file.name);
  }
});

test("only the Tauri carrier calls the shell", () => {
  for (const file of code) {
    if (file.name === "tauri.ts") continue;
    assert.ok(!/@tauri-apps|\binvoke\b|\bChannel\b/.test(bare(file.text)), file.name);
  }
});

test("only h.ts and main.ts touch the page", () => {
  for (const file of code) {
    if (file.name === "h.ts" || file.name === "main.ts") continue;
    assert.ok(
      !/\bdocument\b|\bwindow\b|\blocation\b|(?<![.\w"])history\b/.test(bare(file.text)),
      file.name,
    );
  }
});

test("every .ts and .css file starts with its SPDX line", () => {
  for (const file of files) {
    if (file.name.endsWith(".ts")) {
      assert.ok(file.text.startsWith("// SPDX-License-Identifier: LicenseRef-Proprietary\n"));
    }
    if (file.name.endsWith(".css")) {
      assert.ok(file.text.startsWith("/* SPDX-License-Identifier: LicenseRef-Proprietary */\n"));
    }
  }
});

test("the stylesheet sets no font size in px and animates nothing", () => {
  const css = read("screen.css").replace(/\/\*[\s\S]*?\*\//g, "");
  assert.doesNotMatch(css, /font(-size)?\s*:[^;]*\dpx/);
  assert.doesNotMatch(css, /animation|transition|@keyframes/);
});

test("the stylesheet follows the system's colours, contrast and focus", () => {
  const css = read("screen.css");
  for (const part of [
    "color-scheme: light dark",
    "light-dark(",
    "prefers-contrast",
    ":focus-visible",
  ]) {
    assert.ok(css.includes(part), part);
  }
});

test("the stylesheet's generated content holds no word", () => {
  const css = read("screen.css").replace(/\/\*[\s\S]*?\*\//g, "");
  for (const [, content] of css.matchAll(/content\s*:\s*([^;]*);/g)) {
    assert.doesNotMatch(content ?? "", /[A-Za-z]/);
  }
});

test("index.html holds no word, no inline script and no inline style", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  assert.ok(
    html.startsWith("<!doctype html>\n<!-- SPDX-License-Identifier: LicenseRef-Proprietary -->"),
  );
  const tags = html.replace(/<!--[\s\S]*?-->/g, "").replace(/<!doctype html>/i, "");
  assert.equal(tags.replace(/<[^>]*>/g, "").trim(), "");
  assert.doesNotMatch(tags, /<style|\sstyle=|\son[a-z]+=|https?:/);
  for (const [script] of tags.matchAll(/<script[^>]*>/g)) assert.match(script, /\ssrc="\.\//);
  assert.doesNotMatch(tags, /(aria-label|title|alt|placeholder)="[^"]/);
});
