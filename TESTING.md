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
- **The test of making a card uses a real model.** A stand-in does what its script says, so it cannot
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
macOS the check runs `cargo xtask check --fast`, the lint and every test, each to the end whatever fails
(the nextest profile `ci` in `.config/nextest.toml`, which the pipeline selects for every
system); on Linux and Windows it runs
every Rust test with `cargo nextest` and the screens' tests, since `cargo xtask setup` installs
the lint's shell tools only on macOS. Every system then runs the tests that need the pinned `stol` (`--run-ignored only`).

**A system's leg leaves out by name a test that cannot run on its runner, and never counts it passed.** Rust's
test harness has no outcome for "not run": a test that returns early says it passed. Instead, the leg's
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

## What nobody has verified

The rule that a test holds no logic has no check of its own yet. A reader catches a loop or a
branch in a test, not `cargo xtask lint`. Two places keep a loop because the loop is the test: the
`proptest` bodies in `crates/core/tests/runs.rs`, and the async arrangement helpers in
`crates/program/tests/http.rs`. The screens' `test.each` shape has one test so far.
