---
id: voice-window-dump
blocked-by: [voice-window-select]
budget: 1
touches: [crates/service]
brief: plan/issues/voice-window-dump.md
resolves: [VOICE-dump]
approved: 2026-12-05
size: XS
---
# Dump primitive

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`dump::check()` in `crates/service/src/voice/dump.rs` is a stub returning `None`.

## What to build

Implement `dump::check()` — the owner is thinking out loud:
- `say`: `"Listening."`. ≤25 words.
- `wants: Shape::Nothing` — listening.
- `would: None`, `why: None`.

**VOICE-dump** (mute rule): while a dump is open, MUST NOT ask a question. Questions raised
during a dump are queued. In the ladder, Dump sits above Constraint — a dump silences
constraints and deferrals, but a direct question still gets an answer.

Fixture test: open dump → Dump. Mute test: card that would Stab but has open dump → Dump wins.

## Definition of done

`cargo test -p thread-flow-service -- voice_dump` passes.

## Verification

```sh
cargo test -p thread-flow-service -- voice_dump
```
