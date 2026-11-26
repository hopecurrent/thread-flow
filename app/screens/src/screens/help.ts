// SPDX-License-Identifier: LicenseRef-Proprietary
// The help: the catalog's text, with the facts the core sends set into it.
import type { HelpView } from "../../../generated/HelpView.ts";
import { h, type Child, type VNode } from "../h.ts";
import { count, fill, S } from "../strings.ts";

const section = (heading: string, ...children: Child[]): VNode =>
  h("section", {}, h("h2", {}, heading), ...children);
const p = (text: string): VNode => h("p", {}, text);

function permissions(view: HelpView): VNode {
  return h(
    "table",
    {},
    h("caption", {}, S.help.character.caption),
    h(
      "thead",
      {},
      h(
        "tr",
        {},
        h("th", { scope: "col" }, S.help.character.kind),
        h("th", { scope: "col" }, S.help.character.permission),
      ),
    ),
    h(
      "tbody",
      {},
      view.permissions.map((row) =>
        h(
          "tr",
          {},
          h("th", { scope: "row" }, S.kind[row.action]),
          h("td", {}, S.permission[row.permission]),
        ),
      ),
    ),
  );
}

export function help(view: HelpView): VNode {
  const { card, start, character, limits, model, keys, version } = S.help;
  return h(
    "div",
    { class: "help" },
    h("h1", {}, S.help.heading),
    section(card.heading, p(card.text)),
    section(start.heading, p(start.text)),
    section(character.heading, p(character.text), permissions(view)),
    section(
      limits.heading,
      p(fill(limits.text, { n: view.text_bytes })),
      p(count(limits.characters, view.characters_most)),
    ),
    section(
      model.heading,
      p(view.model === undefined ? model.none : fill(model.set, { model: view.model })),
    ),
    section(
      keys.heading,
      p(keys.text),
      h("ul", {}, h("li", {}, keys.list), h("li", {}, keys.open), h("li", {}, keys.back)),
    ),
    section(version.heading, p(fill(version.text, { version: view.version }))),
  );
}
