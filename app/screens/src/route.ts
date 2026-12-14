// SPDX-License-Identifier: LicenseRef-Proprietary
// The page's fragment is the screens' only state: which screen the person is
// on. Fragment to ViewRef and back, and whether a view belongs to a screen.
import type { View } from "../../generated/View.ts";
import type { ViewRef } from "../../generated/ViewRef.ts";
import {
  CARDS_FRAGMENT,
  CARD_FRAGMENT,
  HELP_FRAGMENT,
  HOME_FRAGMENT,
  INBOX_FRAGMENT,
  NEW_FRAGMENT,
  ROSTER_FRAGMENT,
  SETTINGS_FRAGMENT,
  STATUS_FRAGMENT,
  THREAD_FRAGMENT,
  WEAVE_FRAGMENT,
} from "./names.ts";

const NUMBER = /^(0|[1-9][0-9]*)$/;

/** The screen a fragment names; anything else is the home screen. */
export function toRef(fragment: string): ViewRef {
  if (fragment === CARDS_FRAGMENT) return { kind: "list" };
  if (fragment === NEW_FRAGMENT) return { kind: "new" };
  if (fragment === HELP_FRAGMENT) return { kind: "help" };
  if (fragment === STATUS_FRAGMENT) return { kind: "status" };
  if (fragment === SETTINGS_FRAGMENT) return { kind: "settings" };
  if (fragment === ROSTER_FRAGMENT) return { kind: "roster" };
  if (fragment === INBOX_FRAGMENT) return { kind: "inbox" };
  if (fragment.startsWith(THREAD_FRAGMENT)) {
    const [account, ...rest] = fragment.slice(THREAD_FRAGMENT.length).split("/");
    const id = rest.join("/");
    if (account && id) return { kind: "thread", account, id };
  }
  if (fragment.startsWith(WEAVE_FRAGMENT)) {
    const id = fragment.slice(WEAVE_FRAGMENT.length);
    if (id) return { kind: "weave", id };
  }
  if (fragment.startsWith(CARD_FRAGMENT)) {
    const digits = fragment.slice(CARD_FRAGMENT.length);
    const number = Number(digits);
    if (NUMBER.test(digits) && Number.isSafeInteger(number)) return { kind: "card", number };
  }
  return { kind: "home" };
}

/** The fragment that names a screen. */
export function toFragment(ref: ViewRef): string {
  switch (ref.kind) {
    case "home":
      return HOME_FRAGMENT;
    case "list":
      return CARDS_FRAGMENT;
    case "new":
      return NEW_FRAGMENT;
    case "help":
      return HELP_FRAGMENT;
    case "status":
      return STATUS_FRAGMENT;
    case "settings":
      return SETTINGS_FRAGMENT;
    case "roster":
      return ROSTER_FRAGMENT;
    case "inbox":
      return INBOX_FRAGMENT;
    case "thread":
      return `${THREAD_FRAGMENT}${ref.account}/${ref.id}`;
    case "weave":
      return `${WEAVE_FRAGMENT}${ref.id}`;
    case "card":
      return `${CARD_FRAGMENT}${ref.number}`;
  }
}

/** Whether `view` is the screen `ref` names, so a late view never draws over another screen. */
export function shows(ref: ViewRef, view: View): boolean {
  if (ref.kind === "card") return view.kind === "card" && view.number === ref.number;
  if (ref.kind === "thread") {
    return view.kind === "thread" && view.account === ref.account && view.id === ref.id;
  }
  if (ref.kind === "weave") return view.kind === "weave" && view.id === ref.id;
  // The home screen and the cards screen are two drawings of one view.
  if (ref.kind === "home") return view.kind === "list";
  return view.kind === ref.kind;
}
