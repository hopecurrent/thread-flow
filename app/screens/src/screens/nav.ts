// SPDX-License-Identifier: LicenseRef-Proprietary
// The links between the screens, drawn into the page's nav on every screen:
// the inbox, the list, the status of every card, the new card, the settings,
// and the help. The one for the screen in view is marked.
import type { ViewRef } from "../../../generated/ViewRef.ts";
import { h, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { S } from "../strings.ts";

const TO = ["home", "inbox", "list", "status", "new", "roster", "settings", "help"] as const;

export function nav(at: ViewRef): VNode {
  return h(
    "ul",
    {},
    TO.map((kind) =>
      h(
        "li",
        {},
        h(
          "a",
          {
            id: `nav-${kind}`,
            href: toFragment({ kind }),
            "aria-current": kind === at.kind && "page",
          },
          S.nav[kind],
        ),
      ),
    ),
  );
}
