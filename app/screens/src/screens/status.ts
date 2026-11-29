// SPDX-License-Identifier: LicenseRef-Proprietary
// The status screen: every card, ended ones too, each with an icon and one
// word for where it stands, in the core's order. The icon is for the eye;
// the word beside it is what a screen reader says. Under the cards, what
// went wrong since the core started, newest first, and what the models
// cost: each key by day, week, and month, and each character this month.
import type { Fault } from "../../../generated/Fault.ts";
import type { AttentionView } from "../../../generated/AttentionView.ts";
import type { StatusRow } from "../../../generated/StatusRow.ts";
import type { SpendView } from "../../../generated/SpendView.ts";
import type { StatusView } from "../../../generated/StatusView.ts";
import { h, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { cost, count, fill, S, when, who } from "../strings.ts";

function row(card: StatusRow): VNode {
  return h(
    "li",
    { class: `status-${card.status}` },
    h(
      "span",
      { class: "status" },
      h("span", { class: "icon", "aria-hidden": "true" }, S.status.icon[card.status]),
      h("span", { class: "word" }, S.status.is[card.status]),
    ),
    h(
      "a",
      {
        id: `card-${card.number}`,
        href: toFragment({ kind: "card", number: card.number }),
        "data-card": String(card.number),
      },
      card.what,
    ),
    h("span", { class: "doer" }, fill(S.list.doer, { who: who(card.doer) })),
    card.wait &&
      h("span", { class: "wait" }, fill(S.status.wait[card.wait.on], { what: card.wait.what })),
    card.gate &&
      h(
        "span",
        { class: "gate" },
        fill(S.status.gate, {
          outcome: S.card.gateOutcome[card.gate.outcome],
          sha: card.gate.sha,
        }),
      ),
    card.merge &&
      h(
        "span",
        { class: "merge" },
        fill(S.status.merge, { branch: card.merge.branch, sha: card.merge.sha }),
      ),
  );
}

/** The person's own list: what they can act on and what cannot be funneled
 * away automatically. It is titled as their work, not as the machine's. */
function mine(view: AttentionView): VNode | false {
  return (
    view.rows.length > 0 &&
    h(
      "section",
      { class: "mine" },
      h("h2", {}, S.status.mine),
      h(
        "ul",
        {},
        view.rows.map((row) =>
          h(
            "li",
            { class: `attention-${row.kind}` },
            h(
              "a",
              {
                href: toFragment({ kind: "card", number: row.card }),
                "data-card": String(row.card),
              },
              row.what,
            ),
            h("span", { class: "rule" }, row.rule),
          ),
        ),
      ),
    )
  );
}

function fault(told: Fault, at: number): VNode {
  return h(
    "li",
    {},
    h("span", { class: "part" }, S.status.part[told.part]),
    told.card !== null &&
      h(
        "a",
        { id: `fault-${String(at)}`, href: toFragment({ kind: "card", number: told.card }) },
        fill(S.status.faultCard, { n: told.card }),
      ),
    h("time", { datetime: told.at }, when(told.at)),
    h("span", { class: "words" }, told.text),
  );
}

function faults(told: readonly Fault[]): VNode | false {
  return (
    told.length > 0 &&
    h("section", { class: "faults" }, h("h2", {}, S.status.faults), h("ul", {}, told.map(fault)))
  );
}

const cell = (text: string): VNode => h("td", {}, text);
const head = (...names: string[]): VNode =>
  h(
    "thead",
    {},
    h(
      "tr",
      {},
      names.map((name) => h("th", { scope: "col" }, name)),
    ),
  );

/** What the models cost this month; no section when nothing was spent. */
function spend(view: SpendView): VNode | false {
  return (
    view.keys.length > 0 &&
    h(
      "section",
      { class: "spend" },
      h("h2", {}, S.status.spend),
      h(
        "table",
        { class: "keys" },
        head(S.status.key, S.status.today, S.status.week, S.status.month),
        h(
          "tbody",
          {},
          view.keys.map((key) =>
            h(
              "tr",
              {},
              h("th", { scope: "row" }, key.key),
              cell(cost(key.today)),
              cell(cost(key.week)),
              cell(cost(key.month)),
            ),
          ),
        ),
      ),
      view.characters.length > 0 &&
        h(
          "table",
          { class: "characters" },
          head(S.status.character, S.status.month),
          h(
            "tbody",
            {},
            view.characters.map((one) =>
              h("tr", {}, h("th", { scope: "row" }, one.name), cell(cost(one.month))),
            ),
          ),
        ),
    )
  );
}

export function status(view: StatusView): VNode {
  return h(
    "div",
    { class: "status-screen" },
    h("h1", {}, S.status.heading),
    mine(view.attention),
    view.cards.length === 0
      ? h("p", { class: "quiet" }, S.status.empty)
      : h("ul", { class: "statuses" }, view.cards.map(row)),
    view.more > 0 && h("p", { class: "quiet" }, count(S.status.more, view.more)),
    faults(view.faults),
    spend(view.spend),
  );
}
