// SPDX-License-Identifier: LicenseRef-Proprietary
// The keys: a key and where the focus is, to what the page does. Every move
// is also a link or a button; no key writes anything.
import type { ViewRef } from "../../generated/ViewRef.ts";

export type Press = {
  readonly key: string;
  /** Alt, Control, Meta or Shift is held: the key is the system's, not ours. */
  readonly modified: boolean;
  /** The key is held down and repeating. */
  readonly repeat: boolean;
};

export type Where = {
  readonly screen: ViewRef["kind"];
  /** What holds the focus: a box, a button, or nothing of ours. */
  readonly focus: "textarea" | "input" | "button" | "other";
  /** The numbers of the list's cards, in order. */
  readonly cards: readonly number[];
  /** Which of them holds the focus, when one does. */
  readonly at: number | null;
};

export type Todo =
  | { readonly do: "nothing" }
  /** Stop the key doing anything: a held key must not press a button again. */
  | { readonly do: "swallow" }
  | { readonly do: "focus"; readonly index: number }
  | { readonly do: "open"; readonly number: number }
  /** Press the control with this id, so a key does what the button does; open
   *  the card when the screen offers that control no way. */
  | { readonly do: "press"; readonly id: string; readonly card: number }
  | { readonly do: "back" };

const NOTHING: Todo = { do: "nothing" };

function onList(key: string, where: Where): Todo {
  const { at, cards } = where;
  const last = cards.length - 1;
  if (key === "ArrowDown") {
    const index = at === null ? 0 : at + 1;
    return index <= last ? { do: "focus", index } : NOTHING;
  }
  if (key === "ArrowUp") {
    const index = at === null ? last : at - 1;
    return index >= 0 ? { do: "focus", index } : NOTHING;
  }
  if (key === "ArrowRight" || key === "Enter") {
    const number = at === null ? undefined : cards[at];
    return number === undefined ? NOTHING : { do: "open", number };
  }
  return NOTHING;
}

/** On the home screen one card is on show, so Enter opens it and there is
 *  nothing to move between. */
function onHome(key: string, where: Where): Todo {
  const [first] = where.cards;
  if (first === undefined) return NOTHING;
  if (key === "Enter") return { do: "open", number: first };
  // Right accepts where the card can be accepted, and opens it otherwise.
  if (key === "ArrowRight") return { do: "press", id: `home-accept-${first}`, card: first };
  // Down is Later, and left is the cards list: a key presses the button, so
  // the key and the button do exactly one thing between them (C-pass-keys).
  if (key === "ArrowDown") return { do: "press", id: `home-later-${first}`, card: first };
  if (key === "ArrowLeft") return { do: "press", id: `home-back-${first}`, card: first };
  return NOTHING;
}

/** What a key does. */
export function onKey(press: Press, where: Where): Todo {
  if (press.modified || where.focus === "textarea") return NOTHING;
  if (press.repeat && (press.key === "Enter" || press.key === " ")) return { do: "swallow" };
  // A button's Enter is the button's: the browser presses it.
  if (where.focus === "input" || where.focus === "button") return NOTHING;
  if (where.screen === "list") return onList(press.key, where);
  if (where.screen === "home") return onHome(press.key, where);
  return press.key === "ArrowLeft" ? { do: "back" } : NOTHING;
}
