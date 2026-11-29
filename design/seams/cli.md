# The cli seam

**Question.** How does a coding session drive it?

**Answer.** One run does one thing. The command line is read in a fixed order, strictly: an option
or subcommand it does not know is refused, and `--` ends the options. A run that changes something
prints one line saying what is now true; a run that fails prints one plain sentence that names the
next step. The exit status separates a bad command line from a refused change from a store that
would not open.

The requirements are `CLI-*` in [`specs/02-cli.md`](../../specs/02-cli.md). The program is
`thread-flow-cli`; the person never types it.

## Invariants

1. **One run does one thing, in one fixed order** (`CLI-order`). The order is held by the
   `cli_order_*` cases in `crates/cli/tests/main.rs`: help beats an unknown option, help beats an
   argument that is not UTF-8, and help beats an unknown subcommand.
2. **The command line is strict: an unknown option, an unknown subcommand, a missing operand, or an
   option the subcommand does not use is refused** (`CLI-options-strict`, `CLI-error-variants`).
   Held by `crates/cli/tests/command.rs` and the wording cases in `crates/cli/tests/run.rs`.
3. **Every run ends with one of four statuses: 0 worked, 1 the rules refused, 2 the command line
   could not be read, 3 the store would not open** (`CLI-exit-status`, `CLI-store-made`). Held by
   `cli_exit_status_a_refusal_is_status_1_and_a_store_failure_is_status_3`,
   `cli_exit_status_a_store_that_fails_on_entries_is_a_store_failure_for_every_command`, and the
   `main_exits_with_*` cases.
4. **A run that changes something prints one line saying what is now true** (`CLI-one-line-text`,
   `CLI-says-what-changed`). Held by the kept transcripts: `each_session_prints_as_kept`
   (`crates/cli/tests/transcripts.rs`) over `crates/cli/tests/transcripts/*.json`.
5. **A failed run prints one plain sentence that names the next step, and nothing else on standard
   output** (`CLI-error-message`, `CLI-error-adds-nothing`). Held by the transcript baselines and by
   `cli_error_adds_nothing_a_refused_change_never_calls_append`.
6. **A refused change appends nothing** (`CLI-error-adds-nothing`). Held by
   `cli_error_adds_nothing_a_write_on_a_store_that_does_not_build_appends_nothing`.
7. **A read asks the store for the entries exactly once and replays them in order**
   (`CLI-read-only`, `TASK-replay`). Held by
   `task_when_a_run_asks_for_the_entries_exactly_once` and
   `task_replay_the_graph_is_built_from_the_entries_in_order` (`crates/cli/tests/run.rs`).
8. **A stored entry the rules cannot apply is reported by its place, not hidden** (`CLI-wording`,
   `CLI-error-wording`). Held by `cli_error_wording_the_entry_number_counts_from_zero_by_place` and
   the stored-refusal cases in `crates/cli/tests/run.rs`.
9. **The help names every subcommand, option, state, and exit status, and is kept** (`CLI-help`).
   Held by `cli_help_has_47_lines`, the `cli_help_*` cases, and the help block checked in
   `crates/server/tests/args.rs` for the hub's own help; the CLI's help has no snapshot of its own
   beyond the line count and the cases. Proposal: keep the help text as one fixture, so a wording
   change is a diff.
10. **The program never prompts, and reads standard input only where the spec says it does**
    (`CLI-no-prompt`, `CLI-stdin`). A run with no standard input must not wait; the `main.rs` cases
    run the built program and would hang if it did.
11. **A non-UTF-8 argument is a command line that cannot be read, not a panic** (`CLI-order`,
    `UTF-8`). Held by `cli_order_help_beats_an_argument_that_is_not_utf8`.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| an unknown option or subcommand acted on | the parser refuses it before the store is opened; exit 2 |
| `--help` read as a value or after `--` | the order is fixed and tested: `cli_help_after_the_end_mark_is_no_option`, `cli_help_as_an_options_value_is_no_option` |
| a write that appends after a refusal | the run checks, then appends; the refused path never reaches the store's `append` |
| two answers to one read | the read path calls `entries` once; a test counts the calls |
| an error message with more than one sentence, or with a code block | one line, kept as a transcript (`CLI-one-line-text`) |
| output in JSON | the program offers no such option (`CLI-text`) |
| a prompt that waits for a person | the program is for sessions; no prompt path exists (`CLI-no-prompt`) |
| a state or a move the domain does not know | the state names are the domain's, and the parser refuses the rest (`CLI-state-names`, `CLI-moves-named`) |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| the command line cannot be read | `crates/cli/tests/command.rs` and the `main_exits_with_*` cases; exit 2 |
| the rules refuse the change | `crates/cli/tests/run.rs` and the transcript baselines; exit 1, nothing appended |
| the store does not open or does not build | `cli_exit_status_*` cases; exit 3, the path and the reason |
| a stored entry does not apply | the place is named; `cli_error_wording_*` cases |
| the program prints something other than its one answer | the kept transcripts |
| a subcommand or option is removed | `CLI-contract` binds a session; the spec says it has no test. Proposal: a fixture holding the subcommand and option table, compared like a baseline |

## Non-goals

- No daemon, no listener, no socket. The hub is `server`.
- No interactive prompt, no editor, no TUI. A person uses the screens.
- No JSON output and no machine format beyond the one plain line (`CLI-text`).
- No rule of its own: it parses a command line and calls the domain, the store, and the entry
  writer.
- No configuration file. The store comes from an option or the environment (`CLI-env`).
- No network and no model call. A session records what it did; it does not run a character.

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test cli` | parsing, the built program, the store interactions, and the kept transcripts |
| `each_session_prints_as_kept` | every kept session's whole output and exit status |
| `cargo xtask check` | the full run, including coverage and the mutation check |

`CLI-tests-run-the-program` asks that each id of sections 2.2 to 2.5 have a test that runs the
built program and compares all of stdout, all of stderr, and the exit status. The `main.rs` cases do
this for the exit status and the streams, and the transcript cases do it for whole sessions; no
check reads every id against that table. Proposal: generate a transcript case per id row, and keep
the subcommand/option table as one fixture.
