// SPDX-License-Identifier: LicenseRef-Proprietary
// The beep: one sound for one new thing, only when the window has no focus,
// and never more often than the gap.
import assert from "node:assert/strict";
import { test } from "vitest";
import type { AttentionView } from "../../generated/AttentionView.ts";
import { Bell, due, top } from "../src/beep.ts";

const asked = (card: number, summary = "which day?"): AttentionView => ({
  rows: [
    {
      kind: "question",
      card,
      rule: "ATTN-question",
      what: "book the room",
      summary,
      unblocks: 0,
      group: card,
    },
  ],
  working: 1,
  more: 0,
});

/** An audio context that records what the beep does with it. */
function fakeAudio() {
  const tones: number[] = [];
  const context = {
    currentTime: 0,
    destination: {},
    createOscillator: () => ({
      frequency: { value: 0 },
      connect: () => {},
      start: () => tones.push(1),
      stop: (at: number) => tones.push(at),
    }),
    createGain: () => ({ gain: { value: 0 }, connect: () => {} }),
    resume: () => Promise.resolve(),
  };
  return { context: context as unknown as AudioContext, tones };
}

test("the top thing is named by its kind, its card and its words", () => {
  assert.equal(top(asked(4)), "question/4//which day?");
  assert.equal(top({ rows: [], working: 2, more: 0 }), null);
});

test("one boop when quiet becomes wanting, and only without the focus", () => {
  assert.equal(due(true, true, false), true);
  assert.equal(due(true, true, true), false, "the strip is in sight");
  assert.equal(due(false, true, false), false, "already booped for this stretch");
  assert.equal(due(true, false, false), false, "nothing wants the person");
  assert.equal(due(false, false, false), false);
});

test("a bell with no audio is silent, and says so", () => {
  const bell = new Bell();
  assert.equal(bell.ring(), false);
});

test("a bell rings one short tone", () => {
  const bell = new Bell();
  const { context, tones } = fakeAudio();
  bell.open(context);
  assert.equal(bell.ring(), true);
  assert.deepEqual(tones, [1, 0.09], "one tone, started and stopped");
});

test("opening the audio twice keeps the first, so one page rings once", () => {
  const bell = new Bell();
  const first = fakeAudio();
  const second = fakeAudio();
  bell.open(first.context);
  bell.open(second.context);
  assert.equal(bell.ring(), true);
  assert.equal(first.tones.length, 2);
  assert.equal(second.tones.length, 0);
});
