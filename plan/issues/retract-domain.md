---
id: retract-domain
blocked-by: []
budget: 2
touches: [crates/domain]
brief: plan/issues/retract-domain.md
resolves: [VOICE-retract]
approved: 2026-12-05
size: S
---
# Change::Retract lands in the domain

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

No way to undo an entry. The voice spec (`VOICE-retract`) requires the person be able to
retract an entry their answer wrote, with the graph as witness.

## What to build

- Add `Change::Retract { target: EntryId, reason: Option<String> }` to `crates/domain/src/entry.rs`.
- Implement retraction in the domain's apply function: find target, check authorship, check
  card hasn't moved past, check idempotence, remove target, verify graph invariant.
- Property test: apply entry, retract it, assert graph equals the one before.
- Refusal tests: non-existent target, not person's entry, card moved past, second retraction.

## Definition of done

`cargo test -p thread-flow-domain` is green. Property test passes.

## Verification

```sh
cargo test -p thread-flow-domain
```
