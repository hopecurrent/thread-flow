// SPDX-License-Identifier: LicenseRef-Proprietary
// Every name the screens share with the core or with index.html, in one place.

/** Where an intent is posted. */
export const INTENT_PATH = "/intent";
/** Where this page shows its token once and gets its session. */
export const SESSION_PATH = "/session";
/** The header that carries the token. */
export const TOKEN_HEADER = "X-Token";
/** The fragment that hands this page its token: `#token=<token>`. */
export const TOKEN_FRAGMENT = "#token=";
/** The status the core answers a session with. */
export const SESSION_MADE = 204;
/** Where the views stream from. */
export const VIEWS_PATH = "/views";
/** The port Vite serves the screens from while a developer works on them. */
export const DEV_PORT = "1420";
/** The core, seen from a page the core did not serve: the dev server's page, or the shell's. */
export const CORE_URL = "http://127.0.0.1:1421";
/** The header that names this page to the core, so an answer comes to this page alone. */
export const SCREEN_HEADER = "X-Thread-Flow-Screen";
/** The same name, on the stream's address. */
export const SCREEN_PARAM = "screen";
/** The status the core answers an intent with. */
export const ACCEPTED = 202;
/** The body's type. */
export const JSON_TYPE = "application/json";

/** The ids index.html gives its four regions. */
export const NAV_ID = "nav";
export const ALERT_ID = "alert";
export const RAIL_ID = "rail";
export const MAIN_ID = "main";

/** The fragments. A card's is `#card/<number>`, and a weave's is `#weave/<id>`. */
export const HOME_FRAGMENT = "#home";
export const CARDS_FRAGMENT = "#cards";
export const NEW_FRAGMENT = "#new";
export const HELP_FRAGMENT = "#help";
export const INBOX_FRAGMENT = "#inbox";
export const THREAD_FRAGMENT = "#thread/";
export const WEAVE_FRAGMENT = "#weave/";
export const STATUS_FRAGMENT = "#status";
export const SETTINGS_FRAGMENT = "#settings";
export const ROSTER_FRAGMENT = "#roster";
export const CARD_FRAGMENT = "#card/";

/**
 * The core's origin for a page on `port`: its own when a core serves the
 * page, on whatever port the person gave it; the dev server's core on 1421
 * when Vite serves the page; and the shell's core on 1421 when the page has
 * no port, as in the Tauri window.
 */
export function coreOf(port: string): string {
  return port === DEV_PORT || port === "" ? CORE_URL : "";
}

/** The token a fragment hands over, or null when the fragment holds none. */
export function tokenOf(fragment: string): string | null {
  const token = fragment.startsWith(TOKEN_FRAGMENT) ? fragment.slice(TOKEN_FRAGMENT.length) : "";
  return token === "" ? null : token;
}
