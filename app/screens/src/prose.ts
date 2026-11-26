// SPDX-License-Identifier: LicenseRef-Proprietary
// What a model or a person wrote, read as the small part of Markdown the
// models write, into virtual nodes: paragraphs, headings, lists, quotes, code,
// rules and tables; bold, italics, code and links inside a line. It builds
// nodes, never HTML, so nothing written can add markup or script to the page.
// A link shows its words and its address as text: following it would take the
// app's one window away from the screens.
import { h, type Child, type VNode } from "./h.ts";

const FENCE = /^\s*(\x60{3}|~{3})/;
const HEADING = /^(#{1,6})\s+(.*?)\s*#*\s*$/;
const RULE = /^\s*([-*_])(\s*\1){2,}\s*$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const NUMBERED = /^\s*\d{1,9}[.)]\s+(.*)$/;
const QUOTE = /^\s*>\s?(.*)$/;
const TABLE_ROW = /^\s*\|.*\|\s*$/;
const TABLE_RULE = /^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)*\|?\s*$/;

/**
 * The marks inside a line, first match first: code, bold, italics, a link.
 * Code takes its text as it is; the others read their text again.
 */
const INLINE =
  /\x60([^\x60\n]+)\x60|\*\*(\S(?:[^\n]*?\S)?)\*\*|__(\S(?:[^\n]*?\S)?)__|\*(\S(?:[^*\n]*?\S)?)\*|(?<![\p{L}\p{N}])_(\S(?:[^_\n]*?\S)?)_(?![\p{L}\p{N}])|\[([^\]\n]+)\]\(([^)\s]+)\)/gu;

/** The marks inside one line, as text and nodes. */
export function inline(text: string): Child[] {
  const out: Child[] = [];
  let at = 0;
  for (const match of text.matchAll(INLINE)) {
    const [whole, code, bold, bold2, em, em2, label, address] = match;
    if (match.index > at) out.push(text.slice(at, match.index));
    if (code !== undefined) out.push(h("code", {}, code));
    else if (bold !== undefined || bold2 !== undefined)
      out.push(h("strong", {}, ...inline(bold ?? bold2 ?? "")));
    else if (em !== undefined || em2 !== undefined)
      out.push(h("em", {}, ...inline(em ?? em2 ?? "")));
    else if (label !== undefined && address !== undefined)
      out.push(...inline(label), ` (${address})`);
    at = match.index + whole.length;
  }
  if (at < text.length) out.push(text.slice(at));
  return out;
}

/** Lines joined as one paragraph's marks, each line break kept. */
function lines(rows: readonly string[]): Child[] {
  return rows.flatMap((row, index) => (index === 0 ? inline(row) : [h("br"), ...inline(row)]));
}

/** A table row's cells, without the outer bars. */
function cells(row: string): string[] {
  return row
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((cell) => cell.trim());
}

function table(head: string, body: readonly string[]): VNode {
  return h(
    "table",
    {},
    h(
      "thead",
      {},
      h(
        "tr",
        {},
        cells(head).map((cell) => h("th", {}, ...inline(cell))),
      ),
    ),
    h(
      "tbody",
      {},
      body.map((row) =>
        h(
          "tr",
          {},
          cells(row).map((cell) => h("td", {}, ...inline(cell))),
        ),
      ),
    ),
  );
}

/** The rows from `at` on while each matches `pattern`, with what it captured. */
function run(rows: readonly string[], at: number, pattern: RegExp): string[] {
  const found: string[] = [];
  for (let next = at; next < rows.length; next += 1) {
    const match = pattern.exec(rows[next] ?? "");
    if (!match) break;
    found.push(match[1] ?? match[0]);
  }
  return found;
}

/** The blocks of a text, in order. */
export function blocks(text: string): VNode[] {
  const rows = text.replace(/\r\n?/g, "\n").split("\n");
  const out: VNode[] = [];
  let paragraph: string[] = [];
  const flush = () => {
    if (paragraph.length > 0) out.push(h("p", {}, ...lines(paragraph)));
    paragraph = [];
  };
  let at = 0;
  while (at < rows.length) {
    const row = rows[at] ?? "";
    const heading = HEADING.exec(row);
    const fence = FENCE.exec(row);
    if (fence) {
      flush();
      const close = rows.findIndex(
        (later, index) => index > at && later.trim().startsWith(fence[1] ?? "~~~"),
      );
      const end = close === -1 ? rows.length : close;
      out.push(h("pre", {}, h("code", {}, rows.slice(at + 1, end).join("\n"))));
      at = end + 1;
    } else if (row.trim() === "") {
      flush();
      at += 1;
    } else if (heading) {
      flush();
      const level = Math.min((heading[1] ?? "#").length + 2, 6);
      out.push(h(`h${level}`, {}, ...inline(heading[2] ?? "")));
      at += 1;
    } else if (RULE.test(row)) {
      flush();
      out.push(h("hr"));
      at += 1;
    } else if (TABLE_ROW.test(row) && TABLE_RULE.test(rows[at + 1] ?? "")) {
      flush();
      const body = run(rows, at + 2, TABLE_ROW);
      out.push(table(row, body));
      at += 2 + body.length;
    } else if (BULLET.test(row) || NUMBERED.test(row)) {
      flush();
      const numbered = !BULLET.test(row);
      const items = run(rows, at, numbered ? NUMBERED : BULLET);
      out.push(
        h(
          numbered ? "ol" : "ul",
          {},
          items.map((item) => h("li", {}, ...inline(item))),
        ),
      );
      at += items.length;
    } else if (QUOTE.test(row)) {
      flush();
      const quoted = run(rows, at, QUOTE);
      out.push(h("blockquote", {}, ...blocks(quoted.join("\n"))));
      at += quoted.length;
    } else {
      paragraph.push(row);
      at += 1;
    }
  }
  flush();
  return out;
}

/** What someone wrote, read as Markdown, in one block. */
export function prose(text: string): VNode {
  return h("div", { class: "prose" }, ...blocks(text));
}
