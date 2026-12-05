---
id: voice-window-say
blocked-by: [voice-window-select, fault-kind-type]
budget: 2
touches: [crates/service]
brief: plan/issues/voice-window-say.md
resolves: [VOICE-say, VOICE-why, VOICE-ladder, VOICE-confidence]
approved: 2026-12-05
size: S
---
# say composition, confidence, and ladder enforcement

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`say.rs` in `crates/service/src/voice/` is a stub. Every primitive needs a ≤25-word `say`
sentence and a `why` clause naming what answering unblocks. Low-confidence beliefs must be
marked.

## What to build

Replace the stub in `say.rs` with `say` and `why` composition for every primitive.

| primitive | `say` pattern | max words | `why` |
|---|---|---|---|
| Defer | `"nothing needs you"` | 3 | `None` |
| Stab | `"C-{n}: {question}"` | 25 | `Some("That settles {count} decisions.")` |
| Draft | `"C-{n}: {proposal}"` | 25 | `Some("That closes {count} open questions.")` |
| Confirm | `"C-{n}: about to {action}. Go?"` | 25 | `Some("This cannot be undone.")` |
| Verdict | `"C-{n} failed: {kind} in {part}"` | 25 | `None` |
| Constraint | `"C-{n}: you said {rule}. Keep?"` | 25 | `Some("This rule outlives the card.")` |
| Recall | `"C-{n}: {answer}"` | unbounded | `None` |
| Dump | `"Listening."` | 1 | `None` |

**Confidence**: where a belief has low confidence, append to `why`: `" I'm unsure about {aspect}."`.
**Ladder enforcement test**: verify the selection chain never asks for a higher shape when a
lower one is available.

Tests: word-count property (≤25 words, Recall exempt); confidence (low → "unsure", high → clean);
ladder (each adjacent pair).

## Definition of done

`cargo test -p thread-flow-service -- voice` passes. Word-count, confidence, and ladder tests pass.

## Verification

```sh
cargo test -p thread-flow-service -- voice
```
