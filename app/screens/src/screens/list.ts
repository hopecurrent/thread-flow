// SPDX-License-Identifier: LicenseRef-Proprietary
// The list: the cards in the core's order, each one link, with what the core
// says about it in the catalog's words.
import type { CardRow } from "../../../generated/CardRow.ts";
import type { ListView } from "../../../generated/ListView.ts";
import { h, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { count, fill, S, who } from "../strings.ts";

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

export function list(view: ListView): VNode {
  return h(
    "div",
    { class: "list" },
    h("h1", {}, S.list.heading),
    view.cards.length === 0
      ? h("p", { class: "quiet" }, S.list.empty)
      : h("ul", { class: "cards" }, view.cards.map(row)),
    view.more > 0 && h("p", { class: "quiet" }, count(S.list.more, view.more)),
    view.ended > 0 && h("p", { class: "quiet" }, count(S.list.ended, view.ended)),
  );
}
