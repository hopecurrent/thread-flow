# Read this before touching anything

Thread Flow is a local-first, conversational workflow studio. A person describes work in plain
language or shorthand; agents translate that into weaves, run them safely, and surface typed
candidate artifacts for approval. The design has seven nouns: character, weave, card, knowledge,
adapter, candidate, canon (ADRs 0036, 0039). Storage splits into three stores: embedded git for
weaves, analytical SQL for telemetry, SQLite with typed pointers for workspace and canon (ADR
0040). Built-in characters ship as templates; a person can clone one or bring their own provider on
the same runtime.

## A person is read and asked by a model

Thread Flow is model driven, by small cheap models. When a person types or must be asked:

- **Slot filling:** the model reads what they typed and returns the value or "not stated"; code
  validates the value, then uses it.
- **Elicitation:** a character asks for each missing slot, one plain question at a time.

"call it Tiny" → name `Tiny`. Not `call it Tiny` taken as typed, and not a form field.

Designing an input, a question, a setting or a prompt: read `design/policies/models.md` first.
It has the rules, and a table of examples and counter-examples to build from.

## Each fact has one home

Before keeping anything (a file, a setting, a table, a field) or calling a model, read
`design/data.md`: it names the one home and the one writer of each fact, and the one door to a
model. A new fact adds its row there first.

## The parts

| part | where | its job |
|---|---|---|
| domain | `crates/domain` | the records and what must always be true of them: tasks, moves, links, entries, needs, commitments, resources, usage. No IO. |
| ports | `crates/ports` | one trait per outside thing, with the messages that cross it. No implementations. |
| persistence | `crates/persistence` | the store port's two implementations, memory and SQLite, and the shape and migrations. |
| service | `crates/service` | what the system does: intents, views, dispatch, attention, runs, drafts, calls, doers, scripts, permissions, search. |
| walk | `crates/walk` | the walk-through weave's one command: a small model chooses the job and reads each answer, one question at a time, and code checks what it gives; the `thread-flow-walk` binary. The weave is in `weaves/walk-through`. |
| channels | `crates/channels` | email as the first channel: mailbox accounts, threads, messages, and the mail port. |
| inference | `crates/inference` | how one call becomes one turn: the wire, profiles, the catalog, and the reason a call failed. |
| protocol | `crates/protocol` | what the screens and the server agree on: intents down, views up. The only part that generates TypeScript. |
| system | `crates/system` | what differs by operating system, and nothing else: a command started as a tree that ends together, the wait for an ask to stop, a file only this account reads, a process known again, a program on the `PATH`. The one part that names a system. |
| server | `crates/server` | the process host, the data folder, the log, HTTP, and the served screens; the `thread-flow-hub` binary. |
| cli | `crates/cli` | the command line, its order and its exit status; the `thread-flow-cli` binary. |
| testkit | `crates/testkit` | how the tests see the world. A dev-dependency, never in the shipped binary. |
| rubric | `crates/rubric` | the undertaking's pillars, rules, roles, signals, schema, and catalog |
| screens | `app/screens` | TypeScript screens that draw whole views, bundled by Vite |
| shell | `app/src-tauri` | the Tauri 2 shell, which holds the device and, on a desktop, runs the server in its own process; on a phone or tablet it runs none yet |

`specs/` says what each part does and is the normative layer. `design/` explains the shape and why.
`roadmap/` says what ships when. Keep those jobs separate.

## Build and check

- `cargo xtask build [PART...]` builds; `cargo xtask test [PART...]` runs those parts' tests.
- `cargo xtask live [--name N] [--port P] [--model M]` builds the server and the screens and runs one
  server in the foreground, with its own port and data folder; `--plan` prints its command.
- `cargo xtask app [--name N] [--model M]` builds and runs the Tauri shell with the server in its own
  process. `cargo xtask build shell` makes this system's bundle under `target/debug/bundle/`:
  an `app` on macOS, an NSIS installer on Windows, a `deb` on Linux; with `--dump`, each page the
  window draws goes to `DATA/dumps/`.
- `cargo xtask keep-dump [--name N] DUMP FIXTURE` keeps a dump's view as a regression fixture of
  the screens, whose drawn HTML the screens' tests then keep.
- `cargo xtask app --tape` and `cargo xtask live --tape` keep a tape of the service's edge in
  `DATA/tapes/`, and `cargo xtask keep-tape [--name N] TAPE FIXTURE` keeps one for the server's
  tests to replay.
- `cargo xtask stol [--name N] [--data DIR]` fetches the `stol` binary that runs weaves, from the
  one release in `stol.pin`, checks its SHA-256 against the pin, and keeps it as
  `DATA/stol/TAG/stol` (`stol.exe` on Windows); `--plan`
  prints its steps.
- `cargo xtask knowledge QUESTION... [--most N] [--data DIR]` asks the knowledge index over Thread
  Flow's own words one question, with no model, and prints each hit's document, lines, and score.
- `cargo xtask questions [--model PROVIDER/MODEL] [--mode none|look-up]...` asks a model the
  rubric's ten questions about Thread Flow (`crates/testkit/questions/`) through the program's own
  run loop. It asks with no retrieval and with the look-up tool. It grades each answer with no
  model and prints a table. It needs the model running and reachable, so no test runs it.
- `cargo xtask lint` runs every code, test, prose, and duplication check.
- `cargo xtask setup` installs what lint and check need and would otherwise skip; `--check` only
  says what is here.
- The pipeline: `.github/workflows/check.yml` runs on every pull request and on `main`, on macOS,
  Linux and Windows; its header says what each system runs and why, and its job `check` is the
  status branch protection requires. `.github/workflows/mobile.yml` builds the shell's library
  for Android and iOS, weekly and when the shell changes, and blocks nothing.
- `cargo xtask check` is the full run: lint, every test, coverage, the mutation check, and one JUnit
  record outside the tree. Every build step measures itself against it.
- `TESTING.md` says how to write a test here. Read it before writing one.

## Releases

Releases are 0.0.x. The workspace states the version the tree builds, and `cargo xtask release`
tags it and starts the next version. A release works with or without `CHANGELOG.md`; when that file
exists, its section must say what the release does to persistence.

A change to persistence's shape adds one step to the end of `MIGRATIONS` in
`crates/persistence/src/shape.rs`, never edits a released one. Thread Flow brings an older store
forward by itself when it opens it, after a copy; `cargo xtask migrate` does it ahead of time for
every data folder on the desk.

## Rules of this repo

- **Specs, design, roadmap.** A change to behaviour updates `specs/`. A shape or decision updates
  `design/`. A release plan updates `roadmap/`. Do not make one document do another's job.
- **Decisions are ADRs.** A decision is a numbered file in `design/decisions/`, append-only. A
  changed decision gets a new ADR that supersedes the old one. A decision's header carries its
  fields without colons: `- Status Accepted`, `- Date 2026-12-22`, `- Affects …`, `- Specs …`.
  A colon after a field name fails the prose check either way, since `Google.Colons` wants a
  lowercase word after it and `Voices.ColonReveal` refuses one, so no header with colons can pass.
- **Design explains; specs require.** Every requirement in a spec has an id and says MUST, MUST
  NOT, or SHOULD. RFC 2119 and RFC 8174 define those words.
- **Comments point at the design or a spec, never at a removed document.** If a comment needs a
  reason, cite `design/` or the spec id.
- **Traces.** A trace is for test, debug, and triage, never the only oracle. A trace line is a
  fixed `event` with known fields and the file and line of the code that wrote it (`wrote!`),
  never a sentence or a field a model chose; text of a person or a model goes only under
  `verbose`. A test asserts the event stream and the effect (persistence, the view, the file, the
  answer). The model never writes a trace; the composition root does.
- **A red check is the next step.** A failing test, lint finding, or mutation survivor is work,
  not a reason to stop.
- **Held-out tests are the owner's.** They live outside the worktree, and a session neither reads
  nor edits them. `tools/heldout.sh` runs them from `THREAD_FLOW_HELDOUT` after the public tests.
  `tests/conformance.rs` checks the event sequence, and `tools/mutation.sh` checks that the tests
  catch a broken trace.
- **Other projects.** Before writing a claim about Banty or another project, read that project's
  docs. Work that belongs to another project goes into `design/` and the shared notes for that
  project, and the session leaves that project's repo alone.

## Working

- Read `LANES.md` before taking work up: a row for each lane, with its state, its branch, and its doc.
- A run works until its goal holds and `cargo xtask check` passes, or until every step left waits
  on the owner. A commit is a checkpoint: commit, then take up the next step.
- Before ending a turn, list every step left. While any step needs nothing from the owner, do it.
- Write large questions down with numbered choices. Take the choice that stays inside the work and
  that a later commit can undo, write that you took it, and go on. Park a step only when no choice
  qualifies.
- State lives on disk. After each commit, write down what the run finished, the next step, and
  each parked step with its reason.
- Report to the owner in plain chat text, never in a code block. For a plain question of ideas,
  answer plainly and keep the shape light.
