// SPDX-License-Identifier: LicenseRef-Proprietary
// One weave, opened (`specs/11-weaves.md`, `WEAVE-view`): its name and its
// `why`, then each state in the order the weave writes them, with how a
// record rests there and the records held in it. A weave that did not answer
// or did not read is one plain sentence with the reason
// (`WEAVE-view-trouble`).
//
// A state's name, a `why`, a record's id and the reason are the weave's
// words: each is a text child and nothing else, never a link, an id, an
// address or markup (`WEAVE-shown-as-text`). No state is named here
// (`WEAVE-no-names`): the screen reads the kind of rest and the start alone.
import type { WeaveRecordRow } from "../../../generated/WeaveRecordRow.ts";
import type { WeaveStateRow } from "../../../generated/WeaveStateRow.ts";
import type { WeaveView } from "../../../generated/WeaveView.ts";
import { h, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { fill, S, when } from "../strings.ts";

function record(one: WeaveRecordRow): VNode {
  return h(
    "li",
    {},
    h("span", {}, one.id),
    h("span", { class: "quiet" }, S.weave.since),
    h("time", { datetime: one.since }, when(one.since)),
  );
}

function state(one: WeaveStateRow, start: boolean): VNode {
  return h(
    "section",
    { class: "weave-state" },
    h("h3", {}, one.name),
    start && h("p", { class: "quiet" }, S.weave.start),
    one.why !== undefined && h("p", {}, one.why),
    h("p", { class: "quiet" }, one.rest === undefined ? S.weave.noRest : S.weave.rest[one.rest]),
    one.records.length > 0 && h("ul", {}, one.records.map(record)),
    one.records.length === 0 && !one.more && h("p", { class: "quiet" }, S.weave.noRecord),
    one.more && h("p", { class: "quiet" }, S.weave.more),
  );
}

/** One weave. */
export function weave(view: WeaveView): VNode {
  return h(
    "div",
    { class: "weave" },
    h("h1", {}, view.name),
    h(
      "p",
      {},
      h("a", { id: "weave-settings", href: toFragment({ kind: "settings" }) }, S.weave.settings),
    ),
    // Why Thread Flow did not start the weave, as plain text
    // (`WEAVE-runs-fault`).
    view.fault !== undefined && h("p", { class: "why" }, view.fault),
    view.why === undefined
      ? view.trouble === undefined && h("p", { class: "quiet" }, S.weave.noWhy)
      : h("p", {}, view.why),
    view.trouble === undefined
      ? [
          h("h2", {}, S.weave.states),
          ...view.states.map((one) => state(one, one.name === view.start)),
        ]
      : h("p", { class: "why" }, fill(S.weave.trouble, { reason: view.trouble })),
  );
}
