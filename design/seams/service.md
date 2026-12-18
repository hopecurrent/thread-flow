# The service seam

**Question.** What does the system do?

**Answer.** The service is a library: intents come in at one door, views go out, and everything
outside is a port. It checks an intent's shape and size, decides which actions are legal, writes
one entry for each move, runs a card's character, derives what wants the person, and answers each
screen with a whole snapshot. It is the single writer of the store, the sessions, and the audit
file.

The requirements are `CORE-*`, `ASG-*`, `ATTN-*`, `DSP-*`, `DEAL-*`, `AUD-*`, `NOTIFY-*`, `OUT-*`,
`GATE-*`, `MERGE-*`, and `RUN-*` in [`specs/03-service.md`](../../specs/03-service.md), with the
resource and practice requirements in [`specs/06-resources.md`](../../specs/06-resources.md) and
[`specs/09-practice.md`](../../specs/09-practice.md).

## Invariants

1. **The core is a library with no process and no socket** (`CORE-library`). It is held by the
   manifest: the crate has no `tokio`, `axum`, or `reqwest`, and it is never a binary. No test scans
   for a process; the manifest and review are the evidence.
2. **Everything outside is a port, and every port has a fake** (`CORE-ports`). Held by
   `core_new_takes_the_fakes_as_they_are` and the fakes' own tests
   (`crates/service/tests/fakes.rs`); the fakes live in `thread_flow_service::fakes` for the tests
   and in `testkit` for a scenario.
3. **The door checks shape and size before a rule runs** (`CORE-door`, `CORE-intent`). Held by
   `parse_intent_refuses_bytes_that_are_not_json`, `parse_intent_refuses_a_kind_it_does_not_know`,
   `parse_intent_refuses_a_missing_field`, `parse_intent_refuses_a_field_of_the_wrong_type`,
   `parse_intent_takes_an_intent_of_exactly_intent_bytes`, and
   `parse_intent_refuses_an_intent_one_byte_over_intent_bytes`
   (`crates/service/tests/protocol.rs`, against `protocol::parse_intent`).
4. **A view is a whole snapshot, rebuilt from the entries** (`CORE-views`, `CORE-truth`). Held by
   `task_when_every_show_of_cards_replays_the_store` (`crates/service/tests/core.rs`) and the kept
   view baselines in `crates/service/tests/scenarios`.
5. **A refused action writes nothing, and a refusal names its reason and the next step**
   (`CORE-check`, `CORE-nowrite`). Held by the refusal cases in `crates/service/tests/cards.rs`,
   `crates/service/tests/core.rs`, and the `ErrorKind` table in `crates/service/tests/protocol.rs`.
6. **The core is the single writer of the store, the sessions, and the audit file.** `Core::handle`
   takes one intent at a time (`crates/service/src/core.rs`), and the server's writer serialises the
   requests it carries (`crates/server/src/writer.rs`, `a_panic_in_one_write_fails_that_write_alone`).
   No test proves no other module writes; the module graph and review are the evidence. Proposal: a
   lint that refuses an `append` or `write` call outside `core.rs` and the writer.
7. **A card has one live assignment, and dispatch never replaces a name it did not offer**
   (`ASG-one`, `DSP-invariants`). Held by the `stateright` model
   (`crates/service/tests/dispatcher_model.rs`), the ledger's property test, and
   `DSP-tests` cases in `crates/service/tests/dispatch.rs`.
8. **A run has one ending: done, failed, stopped, or a fault kept on the card** (`RUN-*`).
   Held by `a_run_whose_model_answers_ends_done_with_its_last_text`,
   `line_1_a_run_always_ends_whichever_edge_errs`, and
   `line_7_a_stop_before_the_run_ends_it_stopped_with_no_request_made`
   (`crates/server/tests/inner_contract.rs`), and by `crates/service/tests/runs.rs`.
9. **What wants the person is derived and sent once** (`ATTN-derived`, `NOTIFY-transition`,
   `NOTIFY-dedupe`). Held by `crates/service/tests/attention.rs` and
   `crates/service/tests/notify.rs`.
10. **A new card is idempotent on its request key** (`TASK-new`, `CORE-whole`). Held by
    `new_card_is_idempotent_on_its_request_key` and
    `new_card_with_a_known_key_adds_nothing_even_with_other_words` (`crates/service/tests/core.rs`).
11. **Outside events are read once, from a cursor, and a stale answer is not a new one**
    (`OUT-once`, `OUT-stale`, `OUT-cursor`), and a fact that names no card changes none
    (`OUT-card`). Held by `crates/service/tests/outside.rs` and, with a real repository, by
    `crates/server/tests/outside.rs`.
12. **A practice imports and expands by the ledger's rules, or is refused with the step named**
    (`PRAC-import`, `PRAC-expand`). Held by `crates/service/tests/practice.rs` and the domain's
    practice property.
13. **A tape reads the same whichever system wrote it.** A path the tape writes, in a call's
    arguments, in an answer that is a path, and in the start's folders, is in its written form
    (`tape::Written`): its parts separated by `/`, whatever separator the system uses, each part
    unchanged. The path the core uses is never that form; a replay reads it back as a path, and `/`
    separates parts on every system. Held by `crates/service/tests/baselines.rs` and
    `crates/server/tests/tapes.rs`. The tape writes an entry the store takes in the domain's written
    form of an entry, its `Serialize` (`domain.md`, invariant 10), never as `Debug` text: a time is
    `{"secs_since_epoch": S, "nanos_since_epoch": N}`, as `clock.now`'s answer already is. The
    tape writes an error's kind by its name from one table that also reads it back, and a kind
    outside the table is `Other` both ways. The tape keeps the text of an error the system gave as
    the system wrote it: that text is an answer a replay hands back, never compared.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a process, a command line, or a socket inside the core | the crate has no such dependency and no `main`; `CORE-library` |
| an intent of the wrong shape or size reaching a rule | `parse_intent` and `LIMITS` at the door, before any write |
| an action the board does not allow | the action table (`cards::actions`) and the refusal returned before a write |
| a second live assignment for a card | the ledger refuses it; the model checks the split read/write case |
| a view that is a delta, or that the screens must accumulate | every view is a whole snapshot; the protocol has no patch type |
| a notification sent for an unchanged board | the attention transition and its dedupe identity |
| a run with two endings or none | a run is a state machine; the inner contract holds each edge to one ending |
| a card's text, result, or fault entering a trace | the trace's fields are chosen by the composition root; words go only under `verbose` (`LOG-words`) |
| a mailbox, folder, knowledge base, or character used without its registered record | the resource registry is the only way a wrapper names one (`RES-*`) |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| an intent is not JSON, too large, missing a field, or of the wrong type | `crates/service/tests/protocol.rs`, which asserts the `ErrorKind` |
| a move or an action is refused | the refusal cases in `cards.rs`, `core.rs`, and the card baselines |
| the store or the audit file fails | the service's `Failed` path; the server ends with its status, and `crates/service/tests/faults.rs` holds what a fault keeps |
| a model call fails | `INF-reason`; the run ends failed with its words, held by `crates/server/tests/inner_contract.rs` and `crates/service/tests/faults.rs` |
| a run is stopped | `line_7_*` in `crates/server/tests/inner_contract.rs`; a stopped run is no fault (`a_run_that_was_stopped_is_no_fault`) |
| a session or an entry disagrees with the store | the session tests (`crates/service/tests/sessions.rs`) and the trace conformance check |
| an outside read is stale or repeats | `crates/service/tests/outside.rs` |

## Non-goals

- No transport, no HTTP, no Tauri command, no IPC. A wrapper carries the door (`CORE-transport`).
- No persistence implementation. It asks the `Store` port and the server fills it.
- No device: no filesystem, clock, key store, notification, or network. Each is a port.
- No decision about a model's policy. A policy arrives as a field of the call (`INF-nopolicy`).
- No wording a person reads about the undertaking. The rubric's words are `rubric`'s.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test service` | the core's tests, the fakes, the model, and the kept scenarios |
| `the_dispatcher_model_keeps_six_invariants_within_its_budget` | the assignment and dispatch rules over every modelled interleaving |
| `cargo xtask test server --test conformance` | the event sequence of a run against the process model, read after the run |
| `cargo xtask test server --test tapes` | a kept session replayed into a fresh core, turn by turn |
| `cargo xtask check` | lint, every test, coverage, the mutation check, and one JUnit record |

No check holds that only `core.rs` and the server's writer touch the store, and no check holds that
the core stays free of a process or a socket. Proposal: an edge check in `cargo xtask lint` for both,
and a test that every `impl` of a port used by the core names a fake.
