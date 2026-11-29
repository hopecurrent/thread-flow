// SPDX-License-Identifier: LicenseRef-Proprietary
// The list: the cards in the core's order, each one link, with what the core
// says about it in the catalog's words.
import type { AdviceRow } from "../../../generated/AdviceRow.ts";
import type { AdviceView } from "../../../generated/AdviceView.ts";
import type { CardRow } from "../../../generated/CardRow.ts";
import type { ListView } from "../../../generated/ListView.ts";
import { h, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { count, fill, S, when, who } from "../strings.ts";

function facts(card: CardRow): string[] {
  return [
    S.state[card.state],
    fill(S.list.doer, { who: who(card.doer) }),
    card.ready === "waits" && S.list.waits,
    card.run !== "idle" && S.run[card.run],
    card.queued_ahead !== undefined && count(S.list.ahead, card.queued_ahead),
    card.waiting > 0 && count(S.list.waiting, card.waiting),
  ].filter((fact) => fact !== false);
}

function row(card: CardRow): VNode {
  const about = `about-${card.number}`;
  return h(
    "li",
    { class: card.owed && "owes" },
    card.owed && h("strong", { class: "owed" }, S.owed[card.owed]),
    h(
      "a",
      {
        id: `card-${card.number}`,
        href: toFragment({ kind: "card", number: card.number }),
        "data-card": String(card.number),
        "aria-describedby": about,
      },
      card.what,
    ),
    h(
      "p",
      { id: about, class: "facts" },
      facts(card).map((fact) => h("span", {}, fact)),
    ),
  );
}

/** What the dealer says the person should do next, in one section. */
function dealt(advice: AdviceView): VNode | false {
  if (advice.rows.length === 0) return false;
  return h(
    "section",
    { class: "advice" },
    h("h2", {}, S.advice.heading),
    advice.sentence !== undefined && h("p", { class: "sentence" }, advice.sentence),
    advice.rows.map((row: AdviceRow) =>
      h(
        "p",
        { class: "advice-row", "data-card": String(row.card) },
        h("span", { class: "order" }, fill(S.advice.order, { n: row.order + 1 })),
        h("strong", {}, row.what),
        row.action !== undefined && h("span", { class: "move" }, S.card.move[row.action]),
        row.wait !== undefined &&
          h(
            "span",
            { class: "wait" },
            row.wait.until === undefined
              ? fill(S.advice.waits, { what: row.wait.what })
              : fill(S.advice.waitsUntil, { what: row.wait.what, when: when(row.wait.until) }),
          ),
        h("span", { class: "rule" }, fill(S.advice.rule, { rule: row.rule })),
        row.tie.end - row.tie.start > 1 &&
          h("span", { class: "tie" }, fill(S.advice.equal, { n: row.tie.end - row.tie.start - 1 })),
      ),
    ),
  );
}

export function list(view: ListView): VNode {
  return h(
    "div",
    { class: "list" },
    h("h1", {}, S.list.heading),
    dealt(view.advice),
    view.cards.length === 0
      ? h("p", { class: "quiet" }, S.list.empty)
      : h("ul", { class: "cards" }, view.cards.map(row)),
    view.more > 0 && h("p", { class: "quiet" }, count(S.list.more, view.more)),
    view.ended > 0 && h("p", { class: "quiet" }, count(S.list.ended, view.ended)),
  );
}
