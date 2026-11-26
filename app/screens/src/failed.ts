// SPDX-License-Identifier: LicenseRef-Proprietary
// A failure in the catalog's words, as the alert region's content. The plain
// words come first; what the core or the browser said about this one failure
// follows behind a control the person opens, so the reason is always one step
// away and never in the way.
import type { Failed } from "../../generated/Failed.ts";
import { h, type VNode } from "./h.ts";
import { S } from "./strings.ts";

const line = (words: string): VNode => h("p", {}, words);

/** The plain words, then the reason behind a control that opens it; no control when there is no reason. */
function withReason(words: string, reason: string): VNode {
  const why = reason.trim();
  if (why === "") return line(words);
  return h(
    "div",
    {},
    line(words),
    h(
      "details",
      {},
      h("summary", { id: "alert-more" }, S.failed.more),
      h("p", { class: "why" }, why),
    ),
  );
}

/** The core refused an intent: the catalog's words for its error, then the core's reason. */
export function failed(view: Failed): VNode {
  return withReason(S.failed[view.error], view.text);
}

/** The core cannot be reached. */
export function lost(): VNode {
  return line(S.failed.lost);
}

/** The core answered an intent with something other than its yes. */
export function notTaken(): VNode {
  return line(S.failed["not-taken"]);
}

/**
 * The screen itself failed: a view it could not read or draw, or a failure
 * nothing in it caught. The catalog's words, then what the browser said.
 */
export function broke(error: unknown): VNode {
  return withReason(S.failed.broke, error instanceof Error ? error.message : String(error));
}

/** The core does not admit this page: it has shown no token and holds no session. */
export function locked(): VNode {
  return line(S.failed.locked);
}
