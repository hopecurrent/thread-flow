// SPDX-License-Identifier: LicenseRef-Proprietary
// The Inbox: every thread in the connected mailboxes, latest first. Read
// only for now; making a card from a thread comes next.
import type { InboxRow } from "../../../generated/InboxRow.ts";
import type { InboxView } from "../../../generated/InboxView.ts";
import type { MailboxRow } from "../../../generated/MailboxRow.ts";
import { h, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { count, fill, S, when } from "../strings.ts";

const label = (mailboxes: MailboxRow[], account: string): string =>
  mailboxes.find((one) => one.id === account)?.label ?? account;

function row(thread: InboxRow, mailboxes: MailboxRow[]): VNode {
  return h(
    "li",
    { id: `thread-${thread.account}-${thread.id}` },
    h(
      "a",
      {
        id: `thread-${thread.account}-${thread.id}-link`,
        href: toFragment({ kind: "thread", account: thread.account, id: thread.id }),
      },
      h("strong", {}, thread.subject),
    ),
    h("p", { class: "quiet" }, fill(S.inbox.from, { who: thread.participants.join(", ") })),
    h(
      "p",
      { class: "quiet" },
      h("span", {}, label(mailboxes, thread.account)),
      h("span", {}, count(S.inbox.messages, thread.messages)),
      h("span", {}, when(thread.at)),
    ),
  );
}

/** The Inbox. */
export function inbox(view: InboxView): VNode {
  if (view.mailboxes.length === 0) {
    return h(
      "div",
      { class: "inbox" },
      h("h1", {}, S.inbox.heading),
      h("p", { class: "quiet" }, S.inbox.noMailbox),
    );
  }
  return h(
    "div",
    { class: "inbox" },
    h("h1", {}, S.inbox.heading),
    view.threads.length === 0
      ? h("p", { class: "quiet" }, S.inbox.empty)
      : h(
          "ul",
          {},
          view.threads.map((thread) => row(thread, view.mailboxes)),
        ),
  );
}
