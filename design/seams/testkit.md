# The testkit seam

**Question.** How do the tests see the world?

**Answer.** A test sees a fake for each outside thing and a scenario that plays a list of events into
a core over those fakes. The fakes keep the state a test holds, answer each trouble by its own kind,
and make no decision of their own. `testkit` is a dev-dependency; the fakes that the shipped code
needs at run time stay in the crate that uses them (`service::fakes`, the server's replay doubles).

The requirements are `TASK-tests-cover`, `TASK-tests-every-store`, `TASK-tests-mutation`,
`CORE-tests-fakes`, `FOLD-tests`, `KB-tests`, and `MAIL-tests` in the specs, and
`TESTING.md`. ADR 0009 names the part; ADR 0016 keeps the deny-lints off test builds.

## Invariants

1. **`testkit` is a dev-dependency and never ships** (`CORE-tests-fakes`, ADR 0009). The manifests
   of `service` and `server` name it under `[dev-dependencies]` only. No check in the repo holds
   this; the audit's edges pass reads the manifests from outside the worktree. Proposal: a lint step
   that refuses `thread-flow-testkit` in `[dependencies]` and refuses a shipped crate's source that
   names it.
2. **Every fake implements its port and passes the one contract suite** (`TESTING.md`). Held by
   `the_fake_keeps_the_state_a_test_holds`, `the_fake_commits_only_a_change_and_answers_nothing_else`,
   and the rest of `crates/testkit/tests/folder.rs`, and by the knowledge fake's cases in
   `crates/testkit/tests/knowledge.rs`.
3. **A fake answers each trouble by its own kind.** Held by
   `the_fake_answers_each_trouble_by_its_own_kind` and
   `kb_fake_refuses_each_trouble_by_its_own_kind`; `Trouble` is a closed set, so a new failure is a
   new variant a test must name.
4. **A fake keeps the state a test holds, so a test can assert the effect.** Held by
   `the_fake_keeps_the_state_a_test_holds` and `kb_fake_keeps_a_handle_to_its_state`; the folder fake
   records a push and answers once (`the_fake_records_a_push_and_answers_already_once`).
5. **A fake refuses what the real adapter refuses, for the same reason.** The writable branch is
   refused (`the_fake_refuses_the_default_branch_and_force`), a second folder for one card is
   refused (`the_fake_refuses_a_second_folder_for_one_card`), and a denied file is never a hit
   (`kb_fake_a_denied_file_is_never_hit`).
6. **A knowledge fake answers only pointers.** Held by `kb_fake_hit_has_a_pointer_and_no_content`.
7. **A scenario is data, and an unknown field is refused.** `Scenario` derives `Deserialize` with
   `deny_unknown_fields` (`crates/testkit/src/scenario.rs`); a misspelt field is a failed load, not
   an ignored default.
8. **A scenario plays deterministically: the same file gives the same tape and the same trace.**
   The clock is fixed (`FixedClock`), the model is scripted, and the baselines are kept under
   `crates/service/tests/scenarios` and replayed by the server's tape tests.
9. **A fake never decides a rule.** It answers, records, and lets the core decide; a fake with a
   policy would make the test's oracle the fake.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| `testkit` in a shipped binary | the dev-dependency edge; no repo check, only the manifest and the audit (proposal above) |
| a fake that succeeds where the real adapter fails | one `Trouble` variant per refusal, and a test that asserts each |
| a fake that answers with content the port does not carry | the port's type has no such field; the knowledge `Hit` is a pointer (`kb_fake_hit_has_a_pointer_and_no_content`) |
| a scenario with an unknown field | `deny_unknown_fields` |
| a scenario that depends on the wall clock | the clock is the fake's, fixed at noon UTC on 2026-11-21 |
| a test that reaches the network | no network fake is needed; the model is scripted and the mail is a folder |
| a fake shared with the shipped path | the fakes with runtime users stay in their crates; `testkit` holds only the test-facing ones |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| a real adapter and its fake disagree | the contract suite each runs; a new answer must be added to both |
| a fake's trouble is not the real adapter's failure | `the_fake_answers_each_trouble_by_its_own_kind` and `kb_fake_refuses_each_trouble_by_its_own_kind` |
| a scenario file no longer plays the same | the kept baselines under `crates/service/tests/scenarios` and the server's `crates/server/tests/tapes.rs` |
| a fake keeps no state a test can read | `the_fake_keeps_the_state_a_test_holds` and `kb_fake_keeps_a_handle_to_its_state` |
| a fake is used in a shipped path | the manifest and the audit's edges pass; no repo check |

## Non-goals

- No real file, socket, clock, key store, or notification. A test never touches the device.
- No rule and no policy. The fake answers; the core decides.
- No coverage of the real adapters. Each adapter's own crate owns its contract test.
- No test runner, snapshot library, or assertion style. Those are `nextest`, `rstest`, `insta`,
  `proptest`, and `vitest`, named in `TESTING.md`.
- No shipped scenery. A fake with a runtime user stays beside that user.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test testkit` | the folder and knowledge fakes against their contract tests |
| `cargo xtask test service` | a scenario played into the core, and the fakes it uses |
| `cargo xtask test server --test tapes` | a kept session replayed into a fresh core |
| `cargo xtask check` | the full run, including coverage and the mutation check |

No check holds that `testkit` stays out of the shipped binary. Proposal: a lint step and a `cargo
tree` assertion in `cargo xtask build`, both of which fail before a release rather than after one.
