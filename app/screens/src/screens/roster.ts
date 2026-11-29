// SPDX-License-Identifier: LicenseRef-Proprietary
// The roster: who exists, what each can do, what is running, and why the last
// dispatch chose. A blocked card appears once, with the unmet need named.
import type { BlockedCard } from "../../../generated/BlockedCard.ts";
import type { RosterCard } from "../../../generated/RosterCard.ts";
import type { RosterChoice } from "../../../generated/RosterChoice.ts";
import type { RosterDoer } from "../../../generated/RosterDoer.ts";
import type { RosterView } from "../../../generated/RosterView.ts";
import { h, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { fill, S, who } from "../strings.ts";

function doer(one: RosterDoer): VNode {
  return h(
    "li",
    {},
    h("strong", {}, who(one.who)),
    h("span", { class: "quiet" }, one.freeNow ? S.roster.free : S.roster.busy),
    one.cost !== "" && h("span", { class: "quiet" }, fill(S.roster.cost, { cost: one.cost })),
    h(
      "p",
      { class: "quiet" },
      one.capabilities.map((capability) => h("span", {}, capability)),
    ),
    one.running.length > 0 &&
      h(
        "p",
        { class: "quiet" },
        fill(S.roster.running, {
          cards: one.running.map((n) => S.roster.card.replace("{n}", String(n))).join(", "),
        }),
      ),
  );
}

function card(one: RosterCard): VNode {
  return h(
    "li",
    {},
    h(
      "a",
      {
        id: `roster-card-${String(one.number)}`,
        href: toFragment({ kind: "card", number: one.number }),
        "data-card": String(one.number),
      },
      one.what,
    ),
    h("span", { class: "quiet" }, who(one.doer)),
    h("span", { class: "quiet" }, one.state),
    h("p", { class: "quiet" }, fill(S.roster.reason, { reason: one.reason })),
  );
}

function blocked(one: BlockedCard): VNode {
  return h(
    "li",
    {},
    h(
      "a",
      {
        id: `roster-card-${String(one.number)}`,
        href: toFragment({ kind: "card", number: one.number }),
        "data-card": String(one.number),
      },
      one.what,
    ),
    h("p", { class: "why" }, fill(S.roster.reason, { reason: one.reason })),
    one.filtered.length > 0 &&
      h(
        "ul",
        {},
        one.filtered.map((missed) =>
          h("li", {}, fill(S.roster.missed, { doer: who(missed.doer), need: missed.missed })),
        ),
      ),
  );
}

function last(one: RosterChoice): VNode {
  return h(
    "section",
    { class: "last" },
    h("h2", {}, S.roster.last),
    h(
      "p",
      {},
      h(
        "a",
        {
          id: `roster-last-${String(one.card)}`,
          href: toFragment({ kind: "card", number: one.card }),
        },
        S.roster.card.replace("{n}", String(one.card)),
      ),
      h("strong", {}, who(one.doer)),
    ),
    h("p", { class: "quiet" }, fill(S.roster.reason, { reason: one.reason })),
  );
}

/** The Roster. */
export function roster(view: RosterView): VNode {
  return h(
    "div",
    { class: "roster" },
    h("h1", {}, S.roster.heading),
    h(
      "section",
      {},
      h("h2", {}, S.roster.doers),
      view.doers.length === 0
        ? h("p", { class: "quiet" }, S.roster.none)
        : h("ul", {}, view.doers.map(doer)),
    ),
    h(
      "section",
      {},
      h("h2", {}, S.roster.cards),
      view.cards.length === 0
        ? h("p", { class: "quiet" }, S.roster.noCards)
        : h("ul", {}, view.cards.map(card)),
    ),
    view.last && last(view.last),
    h(
      "section",
      {},
      h("h2", {}, S.roster.blocked),
      view.blocked.length === 0
        ? h("p", { class: "quiet" }, S.roster.noBlocked)
        : h("ul", {}, view.blocked.map(blocked)),
    ),
  );
}
