---
id: voice-window-select
blocked-by: [voice-window-types]
budget: 2
touches: [crates/service]
brief: plan/issues/voice-window-select.md
resolves: [VOICE-selection, VOICE-stab, VOICE-nothing, VOICE-defer, VOICE-silence]
approved: 2026-12-05
size: S
---
# voice/ directory, select() skeleton, Defer, and Stab

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

The voice window needs a `select()` function that picks the next primitive from the card,
attention set, and belief graph. No voice module exists yet.

## What to build

Create `crates/service/src/voice/` with:

| file | purpose |
|---|---|
| `mod.rs` | `select()` — the ladder, delegating to per-primitive `check()` |
| `defer.rs` | `window()` — "nothing needs you" fallthrough |
| `stab.rs` | `check()` — node with ≥3 unresolved descendants |
| `draft.rs` | stub returning `None` |
| `confirm.rs` | stub returning `None` |
| `verdict.rs` | stub returning `None` |
| `constraint.rs` | stub returning `None` |
| `recall.rs` | stub returning `None` |
| `dump.rs` | stub returning `None` |
| `say.rs` | stub returning `todo!()` |

Each primitive file exports `pub fn check(card, attention, graph) -> Option<Window>`.
`mod.rs` chains them in ladder order. Stubs return `None` — no `unimplemented!()`.

Add `mod voice;` to `crates/service/src/lib.rs`.

**Defer** — empty attention set → `Window { primitive: Defer, say: "nothing needs you", ... }`.
**Stab** — walk belief graph, pick node with ≥3 unresolved descendants → `Window { primitive: Stab, ... }`.
**VOICE-silence** — unanswered windows defer; `Defer` is the correct fallthrough.

Tests: empty attention → Defer; node with ≥3 descendants → Stab; nodes but none ≥3 → Defer.

## Definition of done

`cargo test -p thread-flow-service -- voice` passes. Directory has 10 files. No `unimplemented!()`.

## Verification

```sh
cargo test -p thread-flow-service -- voice
find crates/service/src/voice -name '*.rs' | wc -l  # 10
```
