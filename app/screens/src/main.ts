// SPDX-License-Identifier: LicenseRef-Proprietary
// The composition root: the page, the protocol, the screens and the keys,
// wired together. Nothing is decided here.
import { Bell, due, top } from "./beep.ts";
import { mount } from "./h.ts";
import { onKey } from "./keys.ts";
import { broke } from "./failed.ts";
import { ALERT_ID, coreOf, HOME_FRAGMENT, MAIN_ID, NAV_ID, RAIL_ID, tokenOf } from "./names.ts";
import { toFragment, toRef } from "./route.ts";
import { card } from "./screens/card.ts";
import { home } from "./screens/home.ts";
import { help } from "./screens/help.ts";
import { list } from "./screens/list.ts";
import { nav } from "./screens/nav.ts";
import { newCard } from "./screens/new.ts";
import { rail } from "./screens/rail.ts";
import { settings } from "./screens/settings.ts";
import { inbox } from "./screens/inbox.ts";
import { thread } from "./screens/thread.ts";
import { status } from "./screens/status.ts";
import type { Send } from "./screens/send.ts";
import { S } from "./strings.ts";
import { overHttp } from "./http.ts";
import { dumper, inApp, overTauri, tauriIpc, type Dump } from "./tauri.ts";
import { start, type Screen } from "./transport.ts";

function region(id: string): HTMLElement {
  const element = document.getElementById(id);
  if (!element) throw new Error(id);
  return element;
}

const navRegion = region(NAV_ID);
const alertRegion = region(ALERT_ID);
const railRegion = region(RAIL_ID);
const mainRegion = region(MAIN_ID);

// The link that opened this page may carry the token. It is taken once and
// leaves the address at once, so it is in no history and no copied link.
const token = tokenOf(location.hash);
if (token !== null) history.replaceState(null, "", HOME_FRAGMENT);

// Whatever fails in the page that nothing caught is told in the alert, so a
// failure is never only in the browser's console.
addEventListener("error", (event) => {
  mount(broke(event.error ?? event.message), alertRegion, document);
});
addEventListener("unhandledrejection", (event) => {
  mount(broke(event.reason), alertRegion, document);
});

const here = () => toFragment(toRef(location.hash));
const drawNav = () => mount(nav(toRef(location.hash)), navRegion, document);

// In the app the core is in the shell's process, reached by Tauri's
// commands; in a browser it is a hub, reached over HTTP.
const carrier = inApp(window)
  ? overTauri(tauriIpc)
  : overHttp({
      core: coreOf(location.port),
      token,
      fetch: (url, init) => fetch(url, init),
      EventSource,
    });

// With dumping on, each page drawn is kept with the view that drew it, so a
// session can read what the window showed.
let dump: ((dump: Dump) => void) | null = null;
if (inApp(window)) {
  void dumper(tauriIpc).then((keep) => {
    dump = keep;
  });
}
const page = () => document.documentElement.outerHTML;

// The beep rings when something new wants the person and the window is not
// the one they are looking at. It never moves them.
const bell = new Bell();
let quiet = true;

function heard(view: Screen): void {
  if (!("attention" in view)) return;
  const wants = top(view.attention) !== null;
  if (due(quiet, wants, document.hasFocus())) bell.ring();
  quiet = !wants;
}

for (const gesture of ["pointerdown", "keydown"] as const) {
  addEventListener(
    gesture,
    () => bell.open(typeof AudioContext === "undefined" ? null : new AudioContext()),
    { once: true },
  );
}

const protocol = start({
  screen: crypto.randomUUID(),
  carrier,
  fragment: () => location.hash,
  go: (fragment) => {
    location.hash = fragment;
  },
  draw: (view) => {
    // The help needs no store, so it carries no attention and no rail.
    if ("attention" in view) mount(rail(view.attention), railRegion, document);
    else railRegion.replaceChildren();
    heard(view);
    mount(screen(view), mainRegion, document);
    // A screen the person has just moved to takes the focus, so a screen
    // reader and the keys start from it.
    const was = mainRegion.dataset.at;
    mainRegion.dataset.at = here();
    if (was !== undefined && was !== here()) mainRegion.focus();
    dump?.({ why: "draw", html: page(), view: JSON.stringify(view) });
  },
  alert: (node) => {
    if (node) mount(node, alertRegion, document);
    else alertRegion.replaceChildren();
    if (node) dump?.({ why: "alert", html: page(), view: null });
  },
});

const send: Send = (intent) => void protocol.send(intent);

function screen(view: Screen) {
  switch (view.kind) {
    case "list":
      // The home screen and the cards screen are two drawings of one view.
      return toRef(location.hash).kind === "home" ? home(view, send) : list(view);
    case "card":
      return card(view, send, crypto.randomUUID());
    case "new":
      return newCard(view, send, crypto.randomUUID());
    case "help":
      return help(view);
    case "settings":
      return settings(view, send);
    case "inbox":
      return inbox(view);
    case "thread":
      return thread(view, send, crypto.randomUUID());
    case "status":
      return status(view);
  }
}

addEventListener("hashchange", () => {
  drawNav();
  void protocol.moved();
});

addEventListener("keydown", (event) => {
  const links = [...mainRegion.querySelectorAll<HTMLAnchorElement>("a[data-card]")];
  const active = document.activeElement;
  const at = links.findIndex((link) => link === active);
  const todo = onKey(
    {
      key: event.key,
      modified: event.altKey || event.ctrlKey || event.metaKey || event.shiftKey,
      repeat: event.repeat,
    },
    {
      screen: toRef(location.hash).kind,
      focus:
        active instanceof HTMLTextAreaElement
          ? "textarea"
          : active instanceof HTMLInputElement
            ? "input"
            : active instanceof HTMLButtonElement
              ? "button"
              : active instanceof HTMLButtonElement
                ? "button"
                : "other",
      cards: links.map((link) => Number(link.dataset.card)),
      at: at < 0 ? null : at,
    },
  );
  if (todo.do === "nothing") return;
  event.preventDefault();
  if (todo.do === "focus") links[todo.index]?.focus();
  if (todo.do === "open") location.hash = toFragment({ kind: "card", number: todo.number });
  if (todo.do === "press") {
    const control = document.getElementById(todo.id);
    if (control) control.click();
    else location.hash = toFragment({ kind: "card", number: todo.card });
  }
  if (todo.do === "back") location.hash = HOME_FRAGMENT;
});

document.documentElement.lang = S.lang;
document.title = S.title;
navRegion.setAttribute("aria-label", S.nav.label);
drawNav();
