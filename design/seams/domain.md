# The domain seam

**Question.** What are the records, and what must always be true of them?

**Answer.** The domain is the records and the rules over them, with no IO. An entry is the only
record; a task, its state, its level, its readiness, its priority, and its place in the order are
computed from the entries on every read. A change is checked before it becomes an entry, and a
refusal names its reason and leaves the graph as it was.

The requirements are `TASK-*`, `ASG-*`, `GATE-*`, and `MERGE-*` in
[`specs/01-domain.md`](../../specs/01-domain.md). ADR 0009 names the part, and
[`assignment.md`](assignment.md) is the seam inside it that the dispatcher uses.

## Invariants

1. **The entries are the only record.** A task's state, level, readiness, priority, and order are
   derived, never stored (`TASK-derived`, `TASK-store`). Held by
   `crates/domain/tests/derived.rs` and, over a store, by
   `task_when_every_show_of_cards_replays_the_store` in `crates/service/tests/core.rs`.
2. **A refused change changes nothing.** Every rule checks a change before it is kept, and the
   refusal names its reason (`TASK-refused`, `TASK-links-refused`). Held by the
   `*_refused_and_changes_nothing` cases in `crates/domain/tests/entry.rs` and
   `crates/domain/tests/graph.rs`, and by the property
   `a_generated_sequence_keeps_one_live_assignment_and_ever_a_wait_says_what` in
   `crates/domain/tests/assignment.rs`.
3. **A link reaches a known task, joins two distinct tasks, and closes no cycle** (`TASK-links`).
   Held by `an_edge_from_an_unknown_task_is_refused`, `an_edge_to_an_unknown_task_is_refused`,
   `an_edge_of_each_kind_is_kept_apart`, `an_edge_back_along_one_edge_is_a_cycle`, and
   `edges_of_both_kinds_count_together_for_a_cycle` in `crates/domain/tests/graph.rs`.
4. **A task's number is its place and is given once** (`TASK-number`, `TASK-order`). Held by
   `a_new_graph_has_no_task`, `the_names_come_in_the_order_added`, and
   `each_later_task_has_a_larger_name` in `crates/domain/tests/graph.rs`.
5. **A card has at most one live assignment, and every wait names one thing, a bound, and no
   control character** (`ASG-one`, `ASG-wait`). Held by the property
   `a_generated_sequence_keeps_one_live_assignment_and_ever_a_wait_says_what` and the refusals in
   `crates/domain/tests/assignment.rs`. The split of claim into read and write is held by the model
   `a_claim_split_into_read_and_write_gives_two_owners` in `crates/service/tests/dispatcher_model.rs`.
6. **A claim is a permission, not data.** `Claim` is not `Copy`, its fields are private, only the
   ledger makes one, and a change consumes it (`ASG-claim`). Held by the same model, whose every
   step is compared with the ledger in `the_model_and_the_ledger_agree_on_every_step`.
7. **A text is bounded UTF-8 bytes, counted as bytes.** The protocol refuses a text over
   `LIMITS.text_bytes` and one that is empty (`parse_intent_counts_a_text_in_bytes_not_characters`,
   `task_terms_parse_intent_refuses_a_new_cards_text_one_byte_over_text_bytes`). The domain's own
   constructors are held by `What::new` and its table tests; no property test walks every text
   constructor, so a new one can escape the bound. Proposal: one `proptest` over each constructor
   that takes text, asserting the bound and that a cut never splits a character.
8. **Usage is the host's, and a use reads back from its text unchanged.** Held by
   `any_use_reads_back_from_its_text` in `crates/domain/tests/usage.rs`.
9. **A practice expands by a pure function: one step becomes one card shape and the links the step
   names** (`PRAC-expand`, `PRAC-card`). Held by
   `every_generated_step_becomes_one_card_with_the_links_it_named` in
   `crates/domain/tests/practice.rs`.
10. **An entry has one written form, the same on every system, and the domain owns it.** It is
    the `Serialize` of `Entry` and of every type inside it: an enum by its kebab-case name, a doer
    and a wait tagged by `kind`, a name or a text as the bare value, and a time as
    `{"secs_since_epoch": S, "nanos_since_epoch": N}`. It is only written, by the service's tape
    (`service.md`, invariant 13); nothing reads an entry back from it, so no record skips its
    constructor. It never depends on `Debug`. Held by the baselines in
    `crates/service/tests/baselines.rs` and the kept tapes in `crates/server/tests/tapes.rs`.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a task in a state no move reaches | the state changes only through `Commitment::make`, which returns the refusal; the fields are private (`crates/domain/src/commitment.rs`) |
| an entry whose change a rule does not allow | `entry::apply` and `entry::replay` return the change's reason; the graph is unchanged (`crates/domain/src/entry.rs`) |
| a link from a task to itself, a duplicate link, a link to an unknown task, or a cycle | `Graph::link` returns an `Edge` refusal (`crates/domain/tests/graph.rs`) |
| two live assignments for one card | `AssignmentLedger::apply` refuses the second (`ASG-one`) |
| a claim copied, replayed, or made outside the ledger | `Claim` is not `Copy`, its fields are private, and `Change::claim` consumes it (`ASG-claim`) |
| a wait with no name, an empty name, a name over its bound, a control character, or no wait-on | `Wait`'s constructor returns the refusal (`crates/domain/tests/assignment.rs`) |
| a task number reused or a place invented | `Graph::add` hands the next number; a lookup by a number the graph does not know answers nothing |
| a text over the bound, empty, or cut mid-character | the text constructors and `TASK-terms`; see the gap in invariant 7 |
| a priority or a need outside its bound | the type's constructor and the protocol's parse; held by the domain's table tests |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| a rule refuses a change | the `crates/domain/tests` cases that assert both the refusal and the unchanged graph |
| an entry cannot be applied while replaying | `crates/domain/tests/entry.rs`; the service's show path names the entry it could not apply (`crates/service/tests/core.rs`) |
| a generated sequence breaks an assignment invariant | the `proptest` in `crates/domain/tests/assignment.rs`, which asserts the two invariants after every generated change |
| a generated step does not become its cards | the `proptest` in `crates/domain/tests/practice.rs` |
| a byte count is counted as a character count | the table cases in `crates/service/tests/protocol.rs` |
| an arithmetic overflow in level, order, or spend | no property test; the derived tests use fixed graphs. Proposal: a generated graph in `derived.rs` with a bounded size, asserting every level and every sum stays defined. |

## Non-goals

- The domain opens no file, socket, process, environment, or clock. It is property-testable and
  model-checkable without a fake (ADR 0009).
- It does not keep anything. The store port is `ports` and the implementations are `persistence`.
- It does not decide which model, which character, or which policy a card uses. A doer is a value
  here; choosing one is `service` (`DSP-strategy`).
- It does not compute a view. A view is `protocol`, and a screen is `screens`.
- It does not own the shape of a stored entry. It owns the entry record and its written form
  (invariant 10); `persistence` owns the columns and the migrations, which keep a time as the same
  two numbers, seconds and nanoseconds since 1970.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test domain` | every test in `crates/domain/tests` |
| `cargo xtask check` | the full run: lint, every test, coverage, the mutation check, and one JUnit record |
| `the_dispatcher_model_keeps_six_invariants_within_its_budget` and `the_model_and_the_ledger_agree_on_every_step` | the assignment ledger's state machine, against a `stateright` model (`crates/service/tests/dispatcher_model.rs`) |
| `any_use_reads_back_from_its_text` | usage survives its text form |

No check holds that `crates/domain` stays IO-free. The manifest is the only evidence: it depends
on `serde` and `serde_json` alone. Proposal: a lint step in `crates/xtask/src/lint.rs` that refuses
a file under `crates/domain/src` that names `std::fs`, `std::net`, `std::process`, `std::env`, or
`std::time::SystemTime`, and a manifest rule that `thread-flow-domain` has no dependency but `serde`.

No check names every requirement id: the audit's coverage pass finds `TASK-applies`, `TASK-derived`,
`TASK-entry`, `TASK-holds`, `TASK-lapse`, `TASK-links-refused`, `TASK-mark`, and `TASK-store` in no
code or test, against `TASK-tests-cover`. Proposal: a test whose name or doc comment holds each id,
as that requirement asks.
