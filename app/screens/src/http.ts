// SPDX-License-Identifier: LicenseRef-Proprietary
// The door carried over HTTP, to a hub: an intent is posted, the views come
// on a stream of server-sent events, and the page shows its token once for a
// session. fetch and EventSource are handed in, so a test hands in fakes.
import type { Carrier } from "./transport.ts";
import {
  ACCEPTED,
  INTENT_PATH,
  JSON_TYPE,
  SCREEN_HEADER,
  SCREEN_PARAM,
  SESSION_MADE,
  SESSION_PATH,
  TOKEN_HEADER,
  VIEWS_PATH,
} from "./names.ts";

export type Post = {
  readonly method: string;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: string;
};

/** The part of an EventSource the protocol uses. */
export type Source = {
  addEventListener(type: string, listener: (event: MessageEvent<string>) => void): void;
};

/** What HTTP needs from the page. */
export type Net = {
  /** The core's origin; empty when the core serves the page. */
  readonly core: string;
  /** The token this page was handed, or null when it relies on its session. */
  readonly token: string | null;
  fetch(url: string, init: Post): Promise<{ readonly status: number }>;
  readonly EventSource: new (url: string) => Source;
};

/** The door over HTTP. */
export function overHttp(net: Net): Carrier {
  return {
    // Show the token once, or rely on the session this page already holds.
    admit: async () => {
      const answer = await net.fetch(net.core + SESSION_PATH, {
        method: "POST",
        headers: net.token === null ? {} : { [TOKEN_HEADER]: net.token },
        body: "",
      });
      return answer.status === SESSION_MADE;
    },
    post: async (intent, screen) => {
      const answer = await net.fetch(net.core + INTENT_PATH, {
        method: "POST",
        headers: { "Content-Type": JSON_TYPE, [SCREEN_HEADER]: screen },
        body: JSON.stringify(intent),
      });
      return answer.status === ACCEPTED;
    },
    // A key never crosses HTTP: the hub has no keychain, and Settings shows no field.
    key: () => Promise.resolve(false),
    listen: (screen, on) => {
      const source = new net.EventSource(
        `${net.core}${VIEWS_PATH}?${SCREEN_PARAM}=${encodeURIComponent(screen)}`,
      );
      source.addEventListener("open", () => on.opened());
      source.addEventListener("error", () => on.lost());
      source.addEventListener("message", (event) => on.view(event.data));
    },
  };
}
