// SPDX-License-Identifier: LicenseRef-Proprietary
// The screen that starts a card: one line to say the work, and a send button.
// Sending makes a draft, and the screen follows the core to that card. The
// request key is made once per form and kept on the form, so a second submit
// says the same thing and the core makes one draft.
import type { NewView } from "../../../generated/NewView.ts";
import { isBlank, named, type Fields } from "../form.ts";
import { h, type Handler, type VNode } from "../h.ts";
import { S } from "../strings.ts";
import type { Send } from "./send.ts";

const NO_MODEL = "no-model";

export function newCard(view: NewView, send: Send, request: string): VNode {
  const submit: Handler = (event) => {
    event.preventDefault();
    const form = event.currentTarget as Fields;
    const [what] = named(form, "what");
    if (!what) return;
    if (isBlank(what)) {
      what.focus();
      return;
    }
    const key = form.dataset?.request ?? request;
    send({ kind: "say", text: what.value, request: key });
  };
  return h(
    "div",
    { class: "new" },
    h("h1", {}, S.new.heading),
    h(
      "form",
      { id: "new-card", novalidate: true, "data-request": request, on: { submit } },
      h("label", { for: "what" }, S.new.what),
      h("input", {
        id: "what",
        name: "what",
        type: "text",
        maxlength: String(view.text_bytes),
        "aria-required": "true",
        "aria-describedby": view.character === NO_MODEL ? NO_MODEL : undefined,
      }),
      view.character === NO_MODEL && h("p", { id: NO_MODEL, class: "quiet" }, S.new.noModel),
      h("p", { class: "buttons" }, h("button", { type: "submit", id: "say" }, S.new.send)),
    ),
  );
}
