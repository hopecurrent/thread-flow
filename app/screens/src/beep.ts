// SPDX-License-Identifier: LicenseRef-Proprietary
// The beep: one short sound when something new wants the person and the
// window does not have their eyes. It carries no word, moves
// nothing and takes no key; a person who is looking is told by the rail
// alone, and a person who is away hears one sound for one new thing.
import type { AttentionView } from "../../generated/AttentionView.ts";

/** What the rail points at: the one thing to deal with first. */
export type Top = string | null;

/** The name of the top thing that wants the person, or null when none does. */
export function top(view: AttentionView): Top {
  const [first] = view.rows;
  if (!first) return null;
  return [first.kind, first.card, first.ask ?? "", first.summary ?? ""].join("/");
}

/** Whether a beep is due: the work was quiet and something now wants the
 *  person. One boop for one stretch of wanting, however many things pile up
 *  in it, and none while the page has the person's eyes. */
export function due(wasQuiet: boolean, wants: boolean, hasFocus: boolean): boolean {
  return wasQuiet && wants && !hasFocus;
}

/** The sound: one short tone, once. A page that never had a gesture has no
 *  audio yet, and the beep is silent rather than an error. */
export class Bell {
  private context: AudioContext | null = null;

  /** Opens the page's audio on a gesture, since a browser asks for one. */
  open(audio: AudioContext | null): void {
    if (audio === null || this.context !== null) return;
    this.context = audio;
    void audio.resume?.();
  }

  /** Rings once. Gives whether it rang. */
  ring(): boolean {
    const context = this.context;
    if (context === null) return false;
    const tone = context.createOscillator();
    const gain = context.createGain();
    tone.frequency.value = 880;
    gain.gain.value = 0.05;
    tone.connect(gain);
    gain.connect(context.destination);
    tone.start();
    tone.stop(context.currentTime + 0.09);
    return true;
  }
}
