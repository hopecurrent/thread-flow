// SPDX-License-Identifier: LicenseRef-Proprietary
// The screens' side of the protocol. An intent is sent and forgotten; every
// view arrives on the stream. How the door is carried is a carrier handed in:
// HTTP to a hub (`http.ts`), or Tauri's commands in the app (`tauri.ts`), so a
// test hands in fakes.
import type { Intent } from "../../generated/Intent.ts";
import type { KeyOp } from "../../generated/KeyOp.ts";
import type { View } from "../../generated/View.ts";
import { broke, failed, locked, lost, notTaken } from "./failed.ts";
import type { VNode } from "./h.ts";
import { shows, toFragment, toRef } from "./route.ts";

/** A view that is a screen. */
export type Screen = Extract<
  View,
  {
    kind:
      | "list"
      | "card"
      | "new"
      | "help"
      | "settings"
      | "roster"
      | "inbox"
      | "thread"
      | "weave"
      | "status";
  }
>;

/** What a stream of views tells the protocol. */
export type Listening = {
  /** The stream is open: the core may be a fresh one. */
  opened(): void;
  /** The stream broke. */
  lost(): void;
  /** One view, as the core's JSON. */
  view(text: string): void;
};

/** How the door is carried to the core and back. */
export type Carrier = {
  /** Opens the door: true when this page may use the core. Rejects when the core cannot be reached. */
  admit(): Promise<boolean>;
  /** Sends one intent from `screen`: true when the core took it. Rejects when the core cannot be reached. */
  post(intent: Intent, screen: string): Promise<boolean>;
  /** Sends what the person does with a provider's key, as `post` sends an intent. */
  key(op: KeyOp, screen: string): Promise<boolean>;
  /** Opens the stream of views for `screen`. */
  listen(screen: string, on: Listening): void;
};

/** Everything outside the protocol. */
export type World = {
  /** This page's name for the core: an address, not a secret. */
  readonly screen: string;
  /** How the door is carried. */
  readonly carrier: Carrier;
  /** The page's fragment. */
  fragment(): string;
  /** Sets the page's fragment. */
  go(fragment: string): void;
  /** Draws a screen. */
  draw(view: Screen): void;
  /** Fills the alert region, or empties it. */
  alert(node: VNode | null): void;
};

export type Protocol = {
  /** Posts one intent; a failure to post goes to the alert. */
  send(intent: Intent): Promise<void>;
  /** Sends what the person does with a provider's key; a failure to send goes to the alert. */
  key(op: KeyOp): Promise<void>;
  /** The person moved to another fragment: ask for its screen. */
  moved(): Promise<void>;
};

/** Opens the stream and answers each view as the protocol says. */
export function start(world: World): Protocol {
  const here = () => toRef(world.fragment());

  const taken = async (sent: () => Promise<boolean>): Promise<void> => {
    try {
      if (!(await sent())) world.alert(notTaken());
    } catch {
      world.alert(lost());
    }
  };

  const send = (intent: Intent): Promise<void> => {
    if (intent.kind !== "show") world.alert(null);
    return taken(() => world.carrier.post(intent, world.screen));
  };

  const key = (op: KeyOp): Promise<void> => {
    world.alert(null);
    return taken(() => world.carrier.key(op, world.screen));
  };

  const show = (): Promise<void> => send({ kind: "show", view: here() });

  const receive = (view: View): void => {
    switch (view.kind) {
      case "list":
      case "card":
      case "new":
      case "help":
      case "settings":
      case "roster":
      case "inbox":
      case "thread":
      case "weave":
      case "status":
        if (shows(here(), view)) world.draw(view);
        break;
      case "advice":
        // The advice is drawn on the board, and the rail reads the board's
        // copy. Asking for it alone changes no screen.
        break;
      case "go": {
        const fragment = toFragment(view.view);
        // The page tells us when its fragment changes; when it would not
        // change, ask here.
        if (fragment === toFragment(here())) void show();
        else world.go(fragment);
        break;
      }
      case "changed":
        void show();
        break;
      case "failed":
        world.alert(failed(view));
        break;
      default: {
        // Every kind the core names is drawn above; this line fails the
        // typecheck when a kind arrives without a case here.
        const drawn: never = view;
        void drawn;
        // A core newer than this page may still send a kind this page does not know.
        const unknown: { kind?: unknown } = view;
        world.alert(broke(String(unknown.kind)));
      }
    }
  };

  const listen = (): void => {
    world.carrier.listen(world.screen, {
      // Each time the stream opens the core may be a fresh one: ask again.
      opened: () => {
        world.alert(null);
        void show();
      },
      lost: () => world.alert(lost()),
      // A view that cannot be read or drawn is told in the alert: the screen
      // would otherwise stand as it was, with nothing to say it is stale.
      view: (text) => {
        try {
          receive(JSON.parse(text) as View);
        } catch (error) {
          world.alert(broke(error));
        }
      },
    });
  };

  // The door: only a page the core admits opens the stream.
  const open = async (): Promise<void> => {
    try {
      if (await world.carrier.admit()) listen();
      else world.alert(locked());
    } catch {
      world.alert(lost());
    }
  };
  void open();

  return {
    send,
    key,
    moved: () => {
      world.alert(null);
      return show();
    },
  };
}
