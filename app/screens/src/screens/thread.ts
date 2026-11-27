// SPDX-License-Identifier: LicenseRef-Proprietary
// One email thread, opened: its participants and every message, oldest
// first. Read only for now.
import type { ThreadMessageView } from "../../../generated/ThreadMessageView.ts";
import type { ThreadView } from "../../../generated/ThreadView.ts";
import { h, type VNode } from "../h.ts";
import { S, when } from "../strings.ts";

function message(one: ThreadMessageView): VNode {
  return h(
    "section",
    { class: "message", id: `message-${one.id}` },
    h("p", { class: "quiet" }, h("span", {}, S.thread.from), h("span", {}, one.from)),
    h("p", { class: "quiet" }, h("span", {}, S.thread.to), h("span", {}, one.to.join(", "))),
    h("time", { datetime: one.at }, when(one.at)),
    one.body === ""
      ? h("p", { class: "quiet" }, S.thread.noBody)
      : h("div", { class: "prose" }, h("p", {}, one.body)),
    one.attachments.length > 0 &&
      h(
        "p",
        { class: "quiet" },
        h("span", {}, S.thread.attachments),
        h("span", {}, one.attachments.join(", ")),
      ),
  );
}

/** One thread. */
export function thread(view: ThreadView): VNode {
  return h(
    "div",
    { class: "thread" },
    h("h1", {}, view.subject),
    h(
      "p",
      { class: "quiet" },
      h("span", {}, S.thread.participants),
      h("span", {}, view.participants.join(", ")),
    ),
    view.messages.map(message),
  );
}
