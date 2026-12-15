// SPDX-License-Identifier: LicenseRef-Proprietary
// The door carried over Tauri's commands, in the app, where the core is in
// the shell's own process: `intent` hands one intent to the door, and `views`
// opens a channel the views come down. No token: the page is the app's own.
// The calls are handed in, so a test hands in fakes.
import { Channel, invoke } from "@tauri-apps/api/core";
import type { Carrier } from "./transport.ts";

/** The command an intent goes by. */
export const INTENT_COMMAND = "intent";
/** The command a provider's key goes by. */
export const KEY_COMMAND = "key";
/** The command a stream of views opens by. */
export const VIEWS_COMMAND = "views";
/** The command that says whether the screens dump what they draw. */
export const DUMPING_COMMAND = "dumping";
/** The command that keeps one dump. */
export const DUMP_COMMAND = "dump";

/** One page as a screen drew it, and why: `draw` or `alert`. */
export type Dump = { readonly why: string; readonly html: string; readonly view: string | null };

/** What Tauri's commands need from the page. */
export type Ipc = {
  invoke(command: string, args: Record<string, unknown>): Promise<unknown>;
  /** A channel whose each message goes to `heard`. */
  channel(heard: (text: string) => void): unknown;
};

/** The door over Tauri's commands. A command the shell refuses is an intent not taken. */
export function overTauri(ipc: Ipc): Carrier {
  const taken = (command: string, args: Record<string, unknown>): Promise<boolean> =>
    ipc.invoke(command, args).then(
      () => true,
      () => false,
    );
  return {
    admit: () => Promise.resolve(true),
    post: (intent, screen) => taken(INTENT_COMMAND, { intent: JSON.stringify(intent), screen }),
    key: (op, screen) => taken(KEY_COMMAND, { op: JSON.stringify(op), screen }),
    listen: (screen, on) => {
      const channel = ipc.channel((text) => on.view(text));
      ipc.invoke(VIEWS_COMMAND, { screen, channel }).then(
        () => on.opened(),
        () => on.lost(),
      );
    },
  };
}

/**
 * The way to keep a dump when the shell asks for dumps, or null. A dump that
 * cannot be kept is dropped: dumping looks at the screens and never changes them.
 */
export async function dumper(ipc: Ipc): Promise<((dump: Dump) => void) | null> {
  const on = await ipc.invoke(DUMPING_COMMAND, {}).then(
    (answer) => answer === true,
    () => false,
  );
  if (!on) return null;
  return (dump) => {
    ipc.invoke(DUMP_COMMAND, dump).catch(() => {});
  };
}

/** Whether this page is in the app's window, where Tauri's commands reach the core. */
export function inApp(page: object): boolean {
  return "__TAURI_INTERNALS__" in page;
}

/** Tauri's own calls. */
export const tauriIpc: Ipc = {
  invoke: (command, args) => invoke(command, args),
  channel: (heard) => {
    const channel = new Channel<string>();
    channel.onmessage = heard;
    return channel;
  },
};
