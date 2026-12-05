---
id: voice-window-constraint
blocked-by: [voice-window-select]
budget: 1
touches: [crates/service]
brief: plan/issues/voice-window-constraint.md
resolves: [VOICE-constraint]
approved: 2026-12-05
size: XS
---
# Constraint primitive

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`constraint::check()` in `crates/service/src/voice/constraint.rs` is a stub returning `None`.

## What to build

Implement `constraint::check()` — the owner stated a rule:
- `say`: `"C-{n}: you said {rule}. Keep?"`. ≤25 words.
- `wants: Shape::Value`.
- `would: Change::Rule`.
- `why: Some("This rule outlives the card.")`.

**VOICE-constraint**: recorded against the person, applies to every card.

Fixture test: last entry is a constraint statement → Constraint.

## Definition of done

`cargo test -p thread-flow-service -- voice_constraint` passes.

## Verification

```sh
cargo test -p thread-flow-service -- voice_constraint
```
