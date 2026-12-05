---
id: voice-window-recall
blocked-by: [voice-window-select]
budget: 1
touches: [crates/service]
brief: plan/issues/voice-window-recall.md
resolves: [VOICE-recall]
approved: 2026-12-05
size: XS
---
# Recall primitive

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`recall::check()` in `crates/service/src/voice/recall.rs` is a stub returning `None`.

## What to build

Implement `recall::check()` — the owner asked the machine something:
- `say`: `"C-{n}: {answer}"`. May exceed 25 words — Recall is the one unbounded primitive.
- `wants: Shape::Nothing` — answering.
- `would: None`, `why: None`.

**VOICE-recall**: MUST answer from corpus, not from model recollection.

Fixture test: last entry is a question → Recall.

## Definition of done

`cargo test -p thread-flow-service -- voice_recall` passes.

## Verification

```sh
cargo test -p thread-flow-service -- voice_recall
```
