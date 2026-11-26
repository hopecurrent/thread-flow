// SPDX-License-Identifier: LicenseRef-Proprietary
// The home screen: the one card to deal with first, why it is first, and the
// way past it. One card fills the screen; the rest wait
// behind it, counted and named at the bottom. Nothing here decides the order:
// the core does, and the screen says what the core's order means.
import type { CardRow } from "../../../generated/CardRow.ts";
import type { ListView } from "../../../generated/ListView.ts";
import { h, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { count, S } from "../strings.ts";
import type { Send } from "./send.ts";

/** Why this card is the one the core put first, in the catalog's words. */
function why(card: CardRow): string {
  if (card.owed !== undefined) return S.home.why.owed;
  if (card.waiting > 0) return count(S.home.why.waiting, card.waiting);
  return S.home.why.first;
}

function theCard(card: CardRow, send: Send): VNode {
  return h(
    "section",
    { class: "home-card" },
    card.owed !== undefined && h("p", {}, h("strong", { class: "owed" }, S.owed[card.owed])),
    h("h1", {}, card.what),
    h("p", { class: "why" }, why(card)),
    card.run !== "idle" && h("p", { class: "quiet" }, S.run[card.run]),
    h(
      "p",
      { class: "buttons" },
      h(
        "a",
        {
          id: `home-open-${card.number}`,
          href: toFragment({ kind: "card", number: card.number }),
          "data-card": String(card.number),
        },
        S.home.open,
      ),
      card.owed === "yes-to-work" &&
        h(
          "button",
          {
            type: "button",
            id: `home-accept-${card.number}`,
            on: { click: () => send({ kind: "move", card: card.number, action: "accept" }) },
          },
          S.card.move.accept,
        ),
      h(
        "a",
        {
          id: `home-back-${card.number}`,
          href: toFragment({ kind: "list" }),
        },
        S.nav.list,
      ),
      h(
        "button",
        {
          type: "button",
          id: `home-later-${card.number}`,
          on: { click: () => send({ kind: "later", card: card.number }) },
        },
        S.home.later,
      ),
    ),
  );
}

export function home(view: ListView, send: Send): VNode {
  const [first, ...rest] = view.cards;
  return h(
    "div",
    { class: "home" },
    h("h2", { class: "quiet" }, S.home.heading),
    first === undefined
      ? h(
          "p",
          { class: "quiet" },
          S.home.empty,
          " ",
          h("a", { id: "home-new", href: toFragment({ kind: "new" }) }, S.home.nothing),
        )
      : theCard(first, send),
    rest.length > 0 && h("p", { class: "quiet" }, count(S.home.more, rest.length)),
  );
}
