// SPDX-License-Identifier: LicenseRef-Proprietary
// One email thread, opened: its participants and every message, oldest
// first, and one form that makes a card from the thread. The request key is
// made once per form and kept on the form, so a second submit asks the card
// maker once.
import type { ThreadMessageView } from "../../../generated/ThreadMessageView.ts";
import type { ThreadView } from "../../../generated/ThreadView.ts";
import type { Fields } from "../form.ts";
import { h, type Handler, type VNode } from "../h.ts";
import { S, when } from "../strings.ts";
import type { Send } from "./send.ts";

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
export function thread(view: ThreadView, send: Send, request: string): VNode {
  const submit: Handler = (event) => {
    event.preventDefault();
    const form = event.currentTarget as Fields;
    const key = form.dataset?.request ?? request;
    send({ kind: "from-thread", account: view.account, id: view.id, request: key });
  };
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
    h(
      "form",
      { id: "from-thread", novalidate: true, "data-request": request, on: { submit } },
      h("p", { class: "quiet" }, S.thread.make),
      h(
        "p",
        { class: "buttons" },
        h("button", { type: "submit", id: "make-card" }, S.thread.makeCard),
      ),
    ),
  );
}
