---
id: attention-why-field
blocked-by: []
budget: 1
touches: [crates/protocol]
brief: plan/issues/attention-why-field.md
resolves: [ATTN-why]
approved: 2026-12-05
size: XS
---
# Add `why` field to AttentionRow

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`ATTN-why` in `specs/03-service.md` requires every attention row that asks a decision to carry
a clause naming what answering would unblock. `AttentionRow` has no such field.

## Seam

the attention row → the person: a clause naming what answering would unblock.

## What to build

Add one field to `AttentionRow` in `crates/protocol/src/lib.rs`, after `summary`:

```rust
/// What answering would unblock, when the row asks a decision.
/// `None` when the row informs without asking (`ATTN-failed`, `ATTN-stuck`,
/// waits, blocked).
#[serde(skip_serializing_if = "Option::is_none")]
#[ts(optional)]
pub why: Option<String>,
```

Regenerate TypeScript types. Write one test that the field round-trips through serde.

## Definition of done

`cargo check -p thread-flow-protocol` is green. TypeScript types regenerated. Round-trip
test passes.

## Verification

```sh
cargo check -p thread-flow-protocol
cargo nextest run -p thread-flow-protocol -- attention_why
cargo xtask build
```

## Non-goals

- Filling `why` in the attention module.
- Making `summary` non-optional.
- Voice window integration.
