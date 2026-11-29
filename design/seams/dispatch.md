# The dispatch seam

**Question.** How does the dispatcher choose the character that runs a card, and how does one claim
make exactly one owner without a second writer slipping in?

**Answer.** Dispatch is a pure choice over the cast and the card's needs. It writes an assignment
offer; it does not take the claim. The offer names the chosen doer and the reason, and the card's
doer and the assignment's doer agree (`DSP-invariants`). The claim is the ledger's permission value
in `thread_flow_domain::assignment`: `Claim` is not `Copy`, its fields are private, only
`AssignmentLedger::claim` makes one, and `Change::claim` consumes it. A claim is one atomic write
from `offered` to `claimed`, or from `claimed` to `running`; the ledger refuses it from any other
state (`ASG-claim`).

The requirements are `DSP-invariants`, `DSP-strategy`, `DSP-reason`, `ASG-one`, and `ASG-claim` in
[`specs/03-service.md`](../../specs/03-service.md) and
[`specs/06-resources.md`](../../specs/06-resources.md). ADR 0012 decides the strategy;
the assignment record itself is [`assignment.md`](assignment.md).

## The two sides

| side | what it knows |
|---|---|
| `domain` | the `Assignment`, its states, the `Claim` permission, and the refusals |
| `service` | `dispatch::changes`, `dispatch::run`, `doers::choose_with`, and the reason |
| `ports` | `DoerInfo` and the `DoerSource` that gives the cast |
| `persistence` | no new shape: the assignment is an entry, already stored |
| `protocol` | the roster's chosen doer, its reason, and each blocked card |

## The model

`crates/service/tests/dispatcher_model.rs` holds the Stateright model. Its `State` is two cards,
each with a phase, an offer, its claims, its reads, and whether a crash was seen. Its `Action` is
dispatch, claim, start, crash, finish, fail, release, and the two steps of a split claim. Its
`next_state` uses the shipped `doers::choose_with` and `Strategy::Cheapest`, so the model's choice
is the product's choice.

The model checks six invariants. The property names are the seam's words:

| # | invariant | property |
|---|---|---|
| 1 | every claimed card has exactly one owner | `one_owner` |
| 2 | an owner has the capability the card needs | `owner_has_capability` |
| 3 | an owner has availability; a claim never exceeds it | `owner_has_availability` |
| 4 | finished, failed, and released runs keep no claim | `end_releases_claim` |
| 5 | equal-cost candidates do not change with cast order | `equal_cost_order` |
| 6 | a crashed claim recovers with one owner | `crash_recovers_one_owner` |

Two supporting properties keep the six from being vacuous: `dispatch_reaches_an_owner`, a
`sometimes`, and `a_crashed_claim_resumes`, a `sometimes`.

The check is bounded: `target_max_depth(10)` and a ten-second timeout. The correct model completes
in about 0.01 seconds in the debug test profile on the development machine. `cargo xtask check
--fast` runs it with the other service tests.

## The broken claim and its trace

The same model with `split_claim` reads the offer and writes the claim in two steps, as a
read-then-write would. It fails `one_owner`. The named test
`a_claim_split_into_read_and_write_gives_two_owners` asserts this trace:

```text
Dispatch
Read(card 0, alpha)
Read(card 0, beta)
Write(card 0, alpha)
Write(card 0, beta)
```

The last write leaves two owners for card 0, so `one_owner` is the oracle for invariant 1. The
correct model uses `Claim(card 0)` instead: one action, one write, one owner. This is the trace the
seam keeps for the claim, and the reason the production `Claim` type is not `Copy`.

## Non-goals

- **Cost and quality ranking.** ADR 0012 owns the strategy; this seam checks its ordering only when
  costs are equal (`DSP-strategy`).
- **The roster.** `dispatch::roster` reads the ledger and adds no record.
- **A store change.** The model plays over the same entries and the same `AssignmentLedger`.
- **A TLA+ specification.** The interesting claim and crash interleavings are covered by this
  bounded model for now; a TLA+ lease model is a later addition, not a second record here.

## Checks

- `cargo test -p thread-flow-service --test dispatcher_model` runs the correct model, the split
  claim, and the differential test against `dispatch::changes` and `AssignmentLedger`.
- `cargo test -p thread-flow-service --test doers` keeps the equal-cost order by name.
- `cargo test -p thread-flow-domain --test assignment` keeps the claim transitions and refusals.
- `cargo xtask check --fast` is the whole gate.
