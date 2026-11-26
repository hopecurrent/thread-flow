// SPDX-License-Identifier: LicenseRef-Proprietary
// The rail: what wants the person, on every screen, in at most one line. It
// says what is true and nothing else: no link, no handler, no key. The rail never moves the person, and a fan-out
// arrives as one thing because the core groups its rows under the largest
// card over them.
import type { AttentionView } from "../../../generated/AttentionView.ts";
import { h, type VNode } from "../h.ts";
import { count, S } from "../strings.ts";

/** The line for the group the top row belongs to. */
function group(view: AttentionView): string[] {
  const [top] = view.rows;
  if (!top) return [];
  const rows = view.rows.filter((row) => row.group === top.group);
  return [count(S.rail.needs, rows.length), top.what, S.rail.kind[top.kind]];
}

export function rail(view: AttentionView): VNode {
  const line = group(view);
  return h(
    "p",
    { class: "rail", "aria-live": "polite" },
    line.length > 0
      ? line.map((part) => h("span", {}, part))
      : h(
          "span",
          { class: "quiet" },
          view.working === 0 ? S.rail.quietNone : count(S.rail.quiet, view.working),
        ),
  );
}
