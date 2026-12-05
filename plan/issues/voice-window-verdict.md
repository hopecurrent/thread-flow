---
id: voice-window-verdict
blocked-by: [voice-window-select, fault-kind-type]
budget: 1
touches: [crates/service]
brief: plan/issues/voice-window-verdict.md
resolves: [VOICE-verdict]
approved: 2026-12-05
size: XS
---
# Verdict primitive

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`verdict::check()` in `crates/service/src/voice/verdict.rs` is a stub returning `None`.

## What to build

Implement `verdict::check()` — a card has a fault or a finished run:
- Fault: `say: "C-{n} failed: {kind} in {part}"`. Uses `FaultKind`.
- Finished: `say: "C-{n} finished: {outcome}"`.
- `wants: Shape::Nothing` — informing.
- `would: None`, `why: None`.

Fixture tests: card with a fault → Verdict; card with finished run → Verdict with outcome.

## Definition of done

`cargo test -p thread-flow-service -- voice_verdict` passes.

## Verification

```sh
cargo test -p thread-flow-service -- voice_verdict
```
