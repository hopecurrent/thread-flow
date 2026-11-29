# The ports seam

**Question.** What does the inside need from the outside?

**Answer.** One trait for each outside thing, with the messages that cross it, and no
implementation. A port states an answer and its failure; it does not retry, log, decide policy, or
know who fills it. Each trait has one fake for the service's tests and one contract suite that
every real implementation passes.

The requirements are in [`specs/03-service.md`](../../specs/03-service.md) (`CORE-ports`) and
[`specs/01-domain.md`](../../specs/01-domain.md) (`TASK-store`). ADR 0009 names the part; the folder
and knowledge seams are [`folder.md`](folder.md) and [`knowledge.md`](knowledge.md).

## Invariants

1. **A port holds messages and answers, never a device.** `crates/ports/src` has no `impl` of one
   of its own traits for a real type: the mail adapter is in `channels`, the store adapters in
   `persistence`, the fakes in `service` and `testkit`. No check enforces this; the manifest is
   thin but the rule is a review rule. Proposal: a lint step that refuses `impl <Port> for` in
   `crates/ports/src` and refuses a device crate (`rusqlite`, `imap`, `reqwest`, `tokio`) in its
   manifest. The audit's edges pass is the only reader today, and it reads manifests, not how a
   trait is used.
2. **A store only adds an entry; a failed append leaves the store as it was**
   (`Store::append`'s documented contract). Held by the one contract suite, run against both
   implementations: `the_memory_store_keeps_the_contract_every_store_keeps`
   (`crates/persistence/tests/store.rs`) and `a_sqlite_store_keeps_the_contract_every_store_keeps`
   (`crates/persistence/tests/store_sqlite.rs`).
3. **A store that keeps an optional thing keeps the documented default.** A store that keeps no
   setting answers none, and a change to what it does not keep is not an error
   (`crates/ports/tests/store_defaults.rs`). This keeps a fake small without letting a missing
   method panic.
4. **Every implementation of a port passes the one contract suite.** The chat and decisions
   adapters each run `the_*_adapter_keeps_the_contract_every_adapter_keeps`
   (`crates/inference/tests/chat.rs`, `crates/inference/tests/decisions.rs`); the folder and
   knowledge fakes have their own contract tests under `crates/testkit/tests`. There is no registry
   that proves the set is complete. Proposal: one exported contract function per port and a test in
   each implementing crate that calls it, so a new implementation without the call fails to
   compile or shows as a missing test.
5. **A knowledge answer is a pointer, never content** (`KB-authority`). Held by
   `kb_hit_is_a_pointer_with_lines_and_no_content` (`crates/ports/tests/knowledge.rs`); the type has
   no body field, so the state is unrepresentable.
6. **A location is local or remote, never both.** Held by
   `a_local_location_answers_its_path_and_comparisons` and `a_remote_location_has_no_local_path`
   (`crates/ports/tests/folder.rs`).
7. **A shared message is plain data and has one shape for Rust and TypeScript.** The types shared
   with the screens come from `protocol`, which re-exports `PartDraft`; the generated-types check
   holds the TypeScript copy to the Rust shape (`c_generated_types_the_typescript_in_the_repo_matches_the_cores_types`).

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a port that opens a file, a socket, or a process itself | the trait has no method for it; the device is handed in (`INF-nosocket`, `CORE-ports`) |
| a port that knows the store, a card, or a person | its message types name none of them; `INF-apart` holds the strongest case by the manifest |
| a knowledge hit that carries a file's body | `Hit` has a pointer and lines, no body field (`KB-authority`) |
| a location with both a local path and a remote one | the two variants are distinct; the local one answers `Some(path)`, the remote `None` |
| a store method that silently forgets an entry | the documented contract, the memory store's request log, and the SQLite round trip |
| a store default that panics when a fake does not implement it | the default methods return the documented empty answer |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| a real store breaks the append-only contract | the one contract suite, run in memory and in a file |
| a real adapter breaks the inference contract | `the_chat_adapter_keeps_the_contract_every_adapter_keeps` and `the_decisions_adapter_keeps_the_contract_every_adapter_keeps` |
| an adapter opens a network of its own | `INF-nosocket`: the transport is a parameter, and the crate has no HTTP client in its manifest; no test scans for a socket, so the manifest and review are the evidence. Proposal: the same lint as invariant 1, extended to `crates/inference/src` |
| a fake and its real implementation answer differently | the contract suite each runs; a new answer must be added to both |
| a port's message carries a secret into a log | the log's fields are chosen by the composition root, not by the message; `LOG-words` and `the_words_of_a_person_or_a_model_are_kept_only_by_a_verbose_log` (`crates/server/tests/log.rs`) |

## Non-goals

- No implementation, no adapter, no fake in this crate. A fake here would let the service depend on
  test scenery it must not ship.
- No retry, backoff, deadline, or scheduling. A caller decides what a failure means (`INF-reason`
  is the model's reason, not a policy).
- No record, rule, or view. A port's message may carry a record; it does not check one.
- No migration or schema. The store port says what is kept; `persistence` says how.
- No wording for a person. An error is a string or an `io::Error` that a wrapper turns into words.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test ports` | the shape and default tests in `crates/ports/tests` |
| `cargo xtask test persistence` | the store contract suite against both stores |
| `cargo xtask test inference` | the adapter contract suites and the no-wire recordings |
| `cargo xtask test testkit` | the folder and knowledge fakes against their contract tests |
| `cargo xtask lint` | formatting, clippy, clone detection, and the manifest's shape |
| `cargo xtask check` | the full run, including coverage and mutation |

No check in the repo holds the two structural rules: no port implementation in `crates/ports`, and
no device crate in a manifest that only declares a port. The audit's guardrails and edges passes
read the manifests from outside the worktree. Proposal: move both into `cargo xtask lint`, so a red
check appears where a session runs it.
