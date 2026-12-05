---
id: voice-window-types
blocked-by: []
budget: 1
touches: [crates/protocol]
brief: plan/issues/voice-window-types.md
resolves: [VOICE-primitives, VOICE-artifact, VOICE-one, VOICE-window, VOICE-would, VOICE-selection]
approved: 2026-12-05
size: S
---
# Add Primitive, Shape, Window, and Change to protocol

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

The voice client needs types to describe what to do next: which primitive, what shape of
answer, the one sentence to speak, and the entry a yes would write. None of these exist in
protocol.

## Seam

the card → the person: the types that describe what to do next, in 25 words or fewer.
`Window.say` reads from `AttentionRow.summary`; `Window.why` reads from `AttentionRow.why`.
Neither is composed independently — the attention module owns the sentences per `ATTN-summary`
and `ATTN-why` in `specs/03-service.md`.

## What to build

**`Primitive` enum** — eight variants, closed: `Dump`, `Stab`, `Draft`, `Confirm`, `Verdict`,
`Constraint`, `Recall`, `Defer`. Each writes exactly one artifact.

**`Shape` enum** — what the window wants: `Nothing`, `YesNo`, `Correction`, `Value`, `Phrase`.

**`Window` struct:**
```rust
pub struct Window {
    pub primitive: Primitive,
    pub card: Option<u64>,
    pub say: String,           // ≤ 25 words, from AttentionRow.summary
    pub wants: Shape,
    pub would: Option<Change>,
    pub why: Option<String>,   // from AttentionRow.why; None when informing
}
```

**`Change` struct** with `ChangeKind` enum: `Settle`, `Accept`, `Action`, `Rule`.

All types derive `TS`, `Serialize`, `Deserialize`, `Clone`, `Debug`, `PartialEq`, `Eq`.

## Definition of done

`cargo check -p thread-flow-protocol` is green. TypeScript types regenerated.

## Verification

```sh
cargo check -p thread-flow-protocol
cargo xtask build
```
