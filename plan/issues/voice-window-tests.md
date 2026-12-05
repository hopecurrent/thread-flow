---
id: voice-window-tests
blocked-by: [voice-window-draft, voice-window-confirm, voice-window-verdict, voice-window-constraint, voice-window-recall, voice-window-dump, voice-window-say]
budget: 2
touches: [crates/service, crates/testkit, specs/08-voice.md]
brief: plan/issues/voice-window-tests.md
resolves: [VOICE-window, VOICE-one, VOICE-nothing, VOICE-would, VOICE-nofact, VOICE-artifact, VOICE-confidence]
approved: 2026-12-05
size: S
---
# voice-window integration tests and spec closure

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

Cross-cutting properties of the voice window aren't tested: closed-set (two primitives →
distinct artifacts), no-ModelHost compile-time assertion, per-primitive integration through
the full `select()` path, and spec update.

## What to build

- Closed-set test: assert no two primitives write the same entry kind.
- no-ModelHost assertion: compile-time check that `select()` is reachable without a model.
- Per-primitive integration: fixture card → full `select()` → assert `Window` fields.
- Word-count property: iterate all card fixtures, assert `say` ≤ 25 words (except Recall).
- Spec update: mark `VOICE-*` ids covered by tests in `specs/08-voice.md`.

## Definition of done

`cargo test -p thread-flow-service -- voice_integration` passes. All cross-cutting properties
hold. `specs/08-voice.md` updated with test coverage.

## Verification

```sh
cargo test -p thread-flow-service -- voice_integration
```
