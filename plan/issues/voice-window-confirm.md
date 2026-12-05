---
id: voice-window-confirm
blocked-by: [voice-window-select]
budget: 1
touches: [crates/service]
brief: plan/issues/voice-window-confirm.md
resolves: [VOICE-confirm, VOICE-irreversible]
approved: 2026-12-05
size: XS
---
# Confirm primitive

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`confirm::check()` in `crates/service/src/voice/confirm.rs` is a stub returning `None`.

## What to build

Implement `confirm::check()` — an action is irreversible:
- `say`: `"C-{n}: about to {action}. Go?"`. ≤25 words.
- `wants: Shape::YesNo`.
- `would: Change::Action`.
- `why: Some("This cannot be undone.")`.

**VOICE-irreversible**: Confirm MUST say what it is about to do in one sentence.
**Guard**: never the first window of a day for a card.

Fixture test: irreversible action pending → Confirm. Guard test: first interaction today → None.

## Definition of done

`cargo test -p thread-flow-service -- voice_confirm` passes.

## Verification

```sh
cargo test -p thread-flow-service -- voice_confirm
```
