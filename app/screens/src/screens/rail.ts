// SPDX-License-Identifier: LicenseRef-Proprietary
// The rail: what wants the person, on every screen, in at most one line. It
// says what is true and nothing else: no link, no handler, no key. The rail never moves the person, and a fan-out
// arrives as one thing because the core groups its rows under the largest
// card over them.
import type { AdviceView } from "../../../generated/AdviceView.ts";
import type { AttentionView } from "../../../generated/AttentionView.ts";
import { h, type VNode } from "../h.ts";
import { count, fill, S, when } from "../strings.ts";

/** The line for the group the top row belongs to. */
function group(view: AttentionView): string[] {
  const [top] = view.rows;
  if (!top) return [];
  const rows = view.rows.filter((row) => row.group === top.group);
  return [count(S.rail.needs, rows.length), top.what, S.rail.kind[top.kind]];
}

/** The dealer's one line: the top card, and the move or the wait it names. */
function dealt(advice: AdviceView | undefined): string[] {
  const [top] = advice?.rows ?? [];
  if (!top) return [];
  if (top.action !== undefined) return [top.what, S.card.move[top.action]];
  if (top.wait !== undefined) {
    return [
      top.what,
      top.wait.until === undefined
        ? fill(S.advice.waits, { what: top.wait.what })
        : fill(S.advice.waitsUntil, { what: top.wait.what, when: when(top.wait.until) }),
    ];
  }
  return [top.what];
}

export function rail(view: AttentionView, advice?: AdviceView): VNode {
  const dealtLine = dealt(advice);
  const line = dealtLine.length > 0 ? dealtLine : group(view);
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
