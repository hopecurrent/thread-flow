# Testing Thread Flow

How Thread Flow writes its tests, the tools they stand on, and the sources behind the rules.
`design/` explains the system's shape; this file holds the testing practice.

Audience: a session that writes or changes a test.

## The rules

- **A test holds no logic of its own.** It runs as one thread of execution or a plain lookup, with
  neither a loop nor a branch. Where one behaviour has many inputs, the inputs are a table.
- **One test checks one behaviour.**
- **A test's name says what it holds**, in the present tense, as a claim about the code.
- **Arrange, act, assert**, in that order, with nothing else between.
- **A fix carries the test that failed before it.**
- **Every implementation of a port passes the one contract suite.**
- **An invariant over many inputs is a property test**, not a hand-rolled loop of cases.
- **Each test record is one JUnit XML file** for the run, written to the store outside the tree.
- **A covered line that changes fails a test**, so the mutation score measures the suite.
- **Making a card is tested with a real model.** A stand-in does what its script says, so it cannot
  show what a model does. `crates/server/tests/card_with_ollama.rs` runs the card maker against a
  model that Ollama serves on the device, with no app, key, or cost. Run it by hand after a change
  to the card maker's instructions, tools, or bounds; its first lines hold the command. A model's
  answers differ from run to run, so one green run is not proof.
- **The page has a browser test.** `app/screens/e2e/page.spec.ts` opens the built screens in
  Chromium against a hub the test starts. It is the only test that sees the token in the fragment,
  the session cookie, the stream, the nav, and the static bundle. Run it from `app` with
  `npm run e2e`; the screens' happy-dom tests are faster but do not see that layer.
- **The tests keep what each screen draws, as HTML.** `app/screens/test/rendered.test.ts` draws
  every recorded view into a DOM and keeps its HTML under `test/rendered/`. A change to a screen
  shows as a diff there, and stands once a person reviews it and writes the files again with
  `npx vitest run -u`.
- **Every edge has a baseline.** The core's scenarios, the wire's calls, the screens' views, the
  command-line program's transcripts, the hub's words, the shell's page, and the tooling's plans
  each keep a file a test compares on every run. A new case is a new data file beside the others:
  a scenario's events, a call, or a session's command lines. Review a diff with
  `cargo insta review`, or for the screens `npx vitest run -u`.
- **A session in the app becomes a kept tape.** Run the app or the hub with `--tape`, and keep the
  tape with `cargo xtask keep-tape --name N NUMBER FIXTURE`. The server's tests replay it into a
  fresh core and expect the same outcome, turn by turn. A change to the protocol re-records every
  tape from its own session with `THREAD_FLOW_WRITE_TAPES=1 cargo test -p thread-flow-server
--test tapes`; review the diff, and never edit a tape by hand.
- **A fault seen in the app becomes a kept view.** Run the app with `--dump`, find the dump that
  shows the fault, and keep it with `cargo xtask keep-dump --name N NUMBER FIXTURE`. Its view goes
  to `test/views/kept/`, and its HTML to `test/rendered/kept/`. The fix then shows as a diff in
  that HTML. A kept view holds that day's words, so keep only one whose words may go into the
  repo.

## The tools

| where                   | tool                                   | its purpose                                                          |
| ----------------------- | -------------------------------------- | -------------------------------------------------------------------- |
| the core, runner        | `cargo-nextest`                        | one process for each test, retries, sharding, JUnit output           |
| the core, tables        | `rstest`                               | `#[case]` and `#[values]` rows, and fixtures                         |
| the core, snapshots     | `insta`                                | a view or a session kept as one small file, reviewed in the terminal |
| the core, properties    | `proptest`                             | an invariant over generated inputs                                   |
| the core, doubles       | the crate's own fakes                  | one fake for each port                                               |
| the screens, runner     | `vitest`                               | Vite-native tables and snapshots                                     |
| the screens, DOM        | `@testing-library/dom` and `happy-dom` | a mounted view read back by role and text                            |
| the screens, properties | `fast-check`                           | an invariant over generated inputs                                   |

`cargo xtask check` runs `cargo nextest run` when the desk has nextest and `cargo test` otherwise,
then the screens' tests, the coverage report, and the mutation check. The tooling's own record
module writes the JUnit record.

thread-flow can be a folder of its own cards. Their gate runs inside the sandbox, where a test may
not listen on a port, start the sandbox again, or read `.git`, so it runs
`cargo nextest run --workspace --offline --profile card`: `.config/nextest.toml` names the tests it
leaves out and why. The pull request's check still runs them all.

The pull request's check (`.github/workflows/check.yml`) runs on macOS, Linux, and Windows. On
macOS the check runs `cargo xtask check --fast`, the lint, the tests, the screens' tests and the
page, each to the end whatever fails
(the nextest profile `ci` in `.config/nextest.toml`, which the pipeline selects for every
system); on Linux and Windows it runs
the Rust tests with `cargo nextest` and the screens' tests, since `cargo xtask setup` installs
the lint's shell tools only on macOS. Every system then runs the tests that need the pinned `stol` (`--run-ignored only`).

A `full` job runs the checks a pull request should not wait for
(`design/notes/2026-12-21-checks-that-cannot-fail.md`, finding 3). On a pull request it runs
`cargo xtask check --mutation-only`, the mutation check over the changed Rust lines alone, and it
is part of the required `check` status, so a test that passes without exercising the change fails
the merge. On a push to `main` it runs the full `cargo xtask check`, which measures coverage and
runs the mutation check, so the run measures coverage once per merge. The required `check` status
names both jobs.

The Rust tests are in two tiers, and a pull request runs them differently by system; the tiers,
their numbers and the rule are "The two tiers, and the rule" in "What the suite costs" below.

**A system's job leaves out by name a test that cannot run on its runner, and never counts it passed.** Rust's
test harness has no outcome for "not run": a test that returns early says it passed. Instead, the job's
nextest profile leaves the test out, and nextest counts it as skipped in its summary and its
record; the profile says beside the filter why it leaves each out. On Windows that is the profile
`ci-windows`: the tests that run a script in the sandbox, which on Windows needs a setup of the
whole machine that a runner does not have (the lane `sandbox-windows`), and the one test that
holds only on an account that is not elevated, as its name says. Every other test that cannot
run fails.

## The sources

- Gerard Meszaros, _xUnit Test Patterns_ (2007). "Conditional Test Logic" is the smell;
  "Data-Driven Test" is the pattern; the book's whole vocabulary for test doubles (dummy, stub,
  spy, mock, fake) is Thread Flow's.
- _Software Engineering at Google_ (Winters, Manshreck, and Wright, 2020), section 11, the testing
  overview, on test sizes, the test pyramid, and testing behaviour over implementation.
- Kent Beck, _Test-Driven Development_ (2002), for the red-green-refactor step the
  fix-carries-a-test rule follows.
- Bill Wake, "Arrange-Act-Assert" (2001), the shape every test body here takes.
- Koen Claessen and John Hughes, "QuickCheck: A Lightweight Tool for Random Testing of Haskell
  Programs" (ICFP 2000), the property-based testing that `proptest` and `fast-check` carry.
- The tools' own documents: `cargo-nextest`, `rstest`, `insta`, `proptest`, `vitest`, `fast-check`,
  Testing Library, and StrykerJS.

## What the suite costs, 2026-12-21

Three measurements, taken 2026-12-21 on this desk, for the two tiers of
`design/notes/2026-12-21-driving-the-app.md` (section 5). They are this
desk's numbers, not a promise about another machine.

### The pull request's check, step by step

The three most recent completed runs of `check` on `main` that ran every step
(runs 130, 124 and 120; a cancelled run is left out, since it stops mid-step).
Each step's seconds come from the GitHub API: a run's jobs at
`repos/hopecurrent/thread-flow/actions/runs/<id>/jobs`, each job's steps at
`.../actions/jobs/<id>`, each step's `started_at` and `completed_at`. The
systems run different steps on purpose (`.github/workflows/check.yml`): macOS
runs `Lint and test`, Linux and Windows run `Test` and `Test the screens`, and
only Linux installs the Tauri libraries. A step a system does not run shows
`0s`.

Run 130, `bb9cd767`:

| step | linux | macos | windows |
|---|---|---|---|
| Set up job | 1s | 2s | 1s |
| checkout | 1s | 2s | 8s |
| rust-cache | 10s | 23s | 31s |
| Refuse a lock file the run would change | 4s | 11s | 38s |
| Install the Tauri system libraries and the sandbox's programs | 27s | 0s | 0s |
| Install the check's tools | 5s | 34s | 29s |
| Lint and test | 0s | 302s | 0s |
| Test | 102s | 0s | 624s |
| Test the screens | 9s | 0s | 8s |
| Fetch the pinned stol | 1s | 3s | 5s |
| Test with the pinned stol | 11s | 25s | 20s |
| post rust-cache | 0s | 1s | 1s |
| post checkout | 1s | 0s | 2s |
| Complete job | 0s | 2s | 0s |
| **the whole job** | **175s** | **407s** | **769s** |

Run 124, `6bfb540b`:

| step | linux | macos | windows |
|---|---|---|---|
| Set up job | 2s | 1s | 1s |
| checkout | 4s | 3s | 6s |
| rust-cache | 18s | 18s | 33s |
| Refuse a lock file the run would change | 4s | 12s | 45s |
| Install the Tauri system libraries and the sandbox's programs | 47s | 0s | 0s |
| Install the check's tools | 21s | 44s | 26s |
| Lint and test | 0s | 312s | 0s |
| Test | 94s | 0s | 530s |
| Test the screens | 9s | 0s | 5s |
| Fetch the pinned stol | 3s | 2s | 4s |
| Test with the pinned stol | 10s | 28s | 15s |
| post rust-cache | 0s | 0s | 0s |
| post checkout | 0s | 1s | 2s |
| Complete job | 0s | 2s | 0s |
| **the whole job** | **216s** | **426s** | **669s** |

Run 120, `0d17cfb7`:

| step | linux | macos | windows |
|---|---|---|---|
| Set up job | 1s | 1s | 1s |
| checkout | 1s | 4s | 6s |
| rust-cache | 9s | 12s | 25s |
| Refuse a lock file the run would change | 5s | 8s | 30s |
| Install the Tauri system libraries and the sandbox's programs | 28s | 0s | 0s |
| Install the check's tools | 22s | 35s | 31s |
| Lint and test | 0s | 228s | 0s |
| Test | 99s | 0s | 521s |
| Test the screens | 9s | 0s | 5s |
| Fetch the pinned stol | 3s | 2s | 8s |
| Test with the pinned stol | 11s | 16s | 14s |
| post rust-cache | 8s | 19s | 60s |
| post checkout | 0s | 1s | 1s |
| Complete job | 0s | 1s | 0s |
| **the whole job** | **198s** | **329s** | **705s** |

The one step that carries the run is the tests: `Test` on Windows, `Lint and
test` on macOS. Everything else is a minute or two: the cache, the lock-file
refusal, the tools. The Windows leg is the longest, and its `Test`
step alone is longer than the whole Linux job.

### The twenty slowest tests

`cargo nextest run --workspace --no-fail-fast --profile ci-windows --timings`
in the worktree on 2026-12-21: 5,960 tests, 5,943 passed, 17 failed, 32
skipped, 35.7 s of test wall time. The `--timings` flag is unstable in this
nextest build and writes no HTML report here, so the seconds are the ones
nextest prints as each test ends.

| # | test | crate | binary | seconds |
|---|---|---|---|---|
| 1 | `weave_left_a_start_after_a_kill_stops_the_stol_the_killed_program_left` | thread-flow-server | weave_runs | 15.83 |
| 2 | `weave_runs_start_at_its_start_the_server_starts_each_weave_it_runs` | thread-flow-server | weave_runs | 10.53 |
| 3 | `weave_left_a_process_that_could_not_be_stopped_is_told_to_the_root` | thread-flow-server | weave_runs | 10.35 |
| 4 | `cli_next_notes_say_the_largest_limit_for_a_doer_with_the_default_limit` | thread-flow-cli | main | 6.41 |
| 5 | `cli_next_notes_say_the_largest_limit_for_a_doer_with_over_1000_ready` | thread-flow-cli | main | 6.41 |
| 6 | `walk_retry_a_host_that_cannot_be_reached_fails_the_command` | thread-flow-walk | command | 6.17 |
| 7 | `run_forge_flow_a_real_run_commits_and_pushes_one_branch_and_waits` | thread-flow-server | folder | 6.04 |
| 8 | `weave_left_a_process_that_is_not_stopped_is_said_so_and_its_note_stays` | thread-flow-server | supervisor | 5.97 |
| 9 | `fold_calls_gits_merge_lands_on_the_branch_it_names` | thread-flow-server | folder_merge | 5.51 |
| 10 | `weave_env_a_secret_reaches_the_weave_and_no_view_store_threading_or_log` | thread-flow-server | weave_runs | 5.37 |
| 11 | `prog_env_file_a_weave_gets_no_name_of_the_env_file_it_does_not_take` | thread-flow-server | weave_runs | 5.36 |
| 12 | `weave_stop_test_no_process_remains_ten_seconds_after_the_stop_began` | thread-flow-server | supervisor | 5.35 |
| 13 | `weave_stop_test_the_server_leaves_no_child_ten_seconds_after_its_stop_began` | thread-flow-server | weave_runs | 5.34 |
| 14 | `weave_runs_start_a_weave_added_while_the_server_is_up_is_started_then` | thread-flow-server | weave_runs | 5.34 |
| 15 | `weave_runs_start_a_weave_removed_while_the_server_is_up_is_stopped_then` | thread-flow-server | weave_runs | 5.33 |
| 16 | `weave_stop_the_weaves_are_stopped_when_the_stop_begins_with_the_door_still_open` | thread-flow-server | weave_runs | 5.29 |
| 17 | `weave_stop_counts_by_the_steady_clock_whatever_the_wall_clock_says` | thread-flow-server | supervisor | 5.26 |
| 18 | `weave_runs_same_weave_in_the_server_another_weave_at_the_port_is_a_fault` | thread-flow-server | weave_runs | 5.24 |
| 19 | `fold_write_merge_leaves_the_persons_unfinished_merge` | thread-flow-server | folder_merge | 4.93 |
| 20 | `out_cursor_a_merge_after_a_branch_was_deleted_is_seen` | thread-flow-server | outside | 4.92 |

Every one of the twenty starts a process: a weave, a `stol` stand-in, the
built program, or git. The slowest is a weave that is killed and must be seen
to stop.

Seventeen tests failed, none of them the branch's. Eleven are the `disk` and
`files_contract` symlink tests (`os error 1314`); one more is
`thread-flow-walk::finding walk_candidates_a_link_is_not_followed`, the same
cause. Two `xtask::plans` tests fail because this desk has no sandbox runtime
under `app/node_modules`, and two `xtask::migrate` tests fail because this
desk's `AppData` holds a real store. One `thread-flow-walk::weave` test fails
where the walk runs a script. The `accept` and `runner` script tests the note
names are left out by `ci-windows`, so they do not run here.

### How many tests start a process

Counted from `cargo nextest list --workspace` on 2026-12-21: 5,993 tests in
all. Each test binary, a file under `crates/*/tests/` or a crate's own lib or
bin unit tests, is counted as starting a process when its tests run a
script, the sandbox, git, or the `stol` binary, or start the built
`thread-flow-cli`, `thread-flow-hub`, `thread-flow-walk` or `xtask` binary.
A binary is counted whole, from its place in the tree rather than test by
test, so the count can be checked against the files.

**976 tests start a process**, in these binaries:

| crate | binaries | tests |
|---|---|---|
| thread-flow-cli | `main` | 371 |
| thread-flow-server | `accept`, `end_to_end`, `folder`, `folder_merge`, `one_card`, `outside`, `run`, `runner`, `sandbox`, `source`, `supervisor`, `weave_runs` | 287 |
| thread-flow-system | `asked_to_stop`, `known`, `one_part`, `path`, `runnable`, `tree`, `windows` | 62 |
| thread-flow-testkit | `program` | 8 |
| thread-flow-walk | `asking`, `command`, `policy`, `taking`, `walking`, `weave` | 191 |
| xtask | `app`, `build`, `keep`, `knowledge`, `live`, `migrate`, `plans`, `questions`, `release`, `stol`, `story` | 57 |

**5,017 do not**, in every other binary: the domain, inference, persistence,
ports, protocol and rubric crates; the service crate, which runs over its
fakes; the server's `args`, `http`, `disk`, `files_contract`, `door`, `trace`,
`stol`, `weave` and the rest; the shell's own tests; the walk's `finding`,
`forms`, `jobs` and `reading`; the testkit's fakes and contracts; and the
crates' lib and bin unit tests.

A few binaries mix the two: `thread-flow-server::run` starts the built hub for
the tests that read what it prints and runs the rest in process;
`thread-flow-server::source` and `thread-flow-system::path` start a program in
a few tests and none in the rest. Counted whole, those make 976 an upper
bound; the true number is smaller by the tests in those binaries that start
nothing.

The Windows leg leaves out by name 32 of the 5,993: the server's `accept`
binary, its `runner` script tests, one `one_card` test, the
`on_an_account_not_elevated_` test, and the tests `#[ignore]`d for a model or
the `stol` binary. Every one of those starts a process.

### The two tiers, and the rule

The suite is in two tiers, by what a test's binary does rather than where it lives
(`.config/nextest.toml`, the profiles `cheap` and `heavy`). A test that starts a process — a
script, the sandbox, git, the `stol` binary, or a built `thread-flow-cli`, `thread-flow-hub`,
`thread-flow-walk` or `xtask` — is the **heavy** tier; every test that starts none is the
**cheap** tier. A binary is named whole, from the tree rather than test by test, so the count can
be checked against the files; the few binaries that mix the two (the server's `run` and
`source`, the system's `path`) are counted heavy, so the heavy tier is an upper bound.

`cargo nextest list --workspace` on 2026-12-21 gives the two tiers, and they sum to the whole
(the heavy count is A9's 976; the whole suite has grown by two since A9 measured it):

| tier | tests | what it is |
|---|---|---|
| `heavy` | 976 | every test that starts a process |
| `cheap` | 5,019 | every test that starts none |
| the whole suite | 5,995 | `cheap` and `heavy` together |

The rule, and why: a process costs seconds on Linux and minutes on Windows and macOS, so the
heavy tier is what a pull request leaves to Linux, where the same tests pass in seconds.

- **A pull request carries the cheap tier on every system, and the heavy tier on Linux.** Linux
  runs both tiers, so the whole suite runs on every pull request. Windows runs the cheap tier —
  its `disk` and `files_contract` filesystem tests start no process and stay — so the job proves
  the code builds and its platform tests pass. macOS runs the cheap tier beside the lint and the
  page.
- **The desk carries the whole suite on every system.** `cargo xtask check` is unchanged: it
  runs every test, whatever the runner. On a push to main, Windows and macOS run the whole suite
  too, so the heavy tier still runs on every system once per merge.

## What nobody has verified

The rule that a test holds no logic has no check of its own yet. A reader catches a loop or a
branch in a test, not `cargo xtask lint`. Two places keep a loop because the loop is the test: the
`proptest` bodies in `crates/core/tests/runs.rs`, and the async arrangement helpers in
`crates/program/tests/http.rs`. The screens' `test.each` shape has one test so far.
