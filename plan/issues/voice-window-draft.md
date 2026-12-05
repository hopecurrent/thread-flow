---
id: voice-window-draft
blocked-by: [voice-window-select]
budget: 1
touches: [crates/service]
brief: plan/issues/voice-window-draft.md
resolves: [VOICE-draft, VOICE-correction, VOICE-menu]
approved: 2026-12-05
size: XS
---
# Draft primitive

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`draft::check()` in `crates/service/src/voice/draft.rs` is a stub returning `None`.

## What to build

Implement `draft::check()` — a leaf is fully specified but unconfirmed:
- `say`: `"C-{n}: {proposal}"`. ≤25 words.
- `wants: Shape::Correction` — yes, or "yes, but...".
- `would: Change::Accept`.
- `why: Some("That closes {count} open questions.")`.

**VOICE-correction**: Draft must be complete. Never ask to fill a gap the machine could have proposed.
**VOICE-menu**: Propose ONE option, take a correction. Never present a menu.

Fixture test: fully-specified unconfirmed leaf → Draft.

## Definition of done

`cargo test -p thread-flow-service -- voice_draft` passes.

## Verification

```sh
cargo test -p thread-flow-service -- voice_draft
```
