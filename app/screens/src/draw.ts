// SPDX-License-Identifier: LicenseRef-Proprietary
// One view, drawn by the screen that shows it. The page's drawer and a
// workflow's drawer both come here, so a test draws what the person sees.
import type { VNode } from "./h.ts";
import { toRef } from "./route.ts";
import { card } from "./screens/card.ts";
import { help } from "./screens/help.ts";
import { home } from "./screens/home.ts";
import { inbox } from "./screens/inbox.ts";
import { list } from "./screens/list.ts";
import { newCard } from "./screens/new.ts";
import { roster } from "./screens/roster.ts";
import type { Send, SendKey } from "./screens/send.ts";
import { settings } from "./screens/settings.ts";
import { status } from "./screens/status.ts";
import { thread } from "./screens/thread.ts";
import { weave } from "./screens/weave.ts";
import type { Screen } from "./transport.ts";

/** The screen `view` names, drawn with `send`, `sendKey` and the fragment the page is on. */
export function draw(view: Screen, send: Send, sendKey: SendKey, fragment: string): VNode {
  switch (view.kind) {
    case "list":
      // The home screen and the cards screen are two drawings of one view.
      return toRef(fragment).kind === "home" ? home(view, send) : list(view);
    case "card":
      return card(view, send, crypto.randomUUID());
    case "new":
      return newCard(view, send, crypto.randomUUID());
    case "help":
      return help(view);
    case "settings":
      return settings(view, send, sendKey);
    case "roster":
      return roster(view);
    case "inbox":
      return inbox(view);
    case "thread":
      return thread(view, send, crypto.randomUUID());
    case "weave":
      return weave(view);
    case "status":
      return status(view);
  }
}
