---
id: fault-kind-type
blocked-by: []
budget: 2
touches: [crates/protocol, crates/service]
brief: plan/issues/fault-kind-type.md
resolves: [coverage:NOTIFY-content]
approved: 2026-12-05
size: S
---
# FaultKind lands, the sentinel drops

Accepted by the owner, 2026-12-05. Written by the principal.

## Problem

`Fault` has no `kind` — just `text: String`. The sentinel `"no reason given"` (`sessions::NO_REASON`)
fills the absence. The voice window's `Verdict` primitive needs to name the kind of failure.

## What to build

- Add `FaultKind` enum to `crates/protocol`: `Unreachable`, `Errored`, `Overran`, `Refused`,
  `Corrupt`, `Lost`, `Other`.
- Add `kind: FaultKind` to `Fault`. Change `text` to `Option<String>`.
- Remove `sessions::NO_REASON` and all `unwrap_or(NO_REASON)`.
- `fault_entry` writes `kind`; `fault_text` returns `Option<&str>`.
- Round-trip test: construct a Fault with kind + text, serialize through `fault_entry`,
  deserialize, assert both survive.

## Definition of done

`cargo check -p thread-flow-protocol -p thread-flow-service` is green.
`grep -rn NO_REASON crates/service/src/` finds nothing.

## Verification

```sh
cargo check -p thread-flow-protocol -p thread-flow-service
cargo nextest run -p thread-flow-service -- fault_kind_type
```
