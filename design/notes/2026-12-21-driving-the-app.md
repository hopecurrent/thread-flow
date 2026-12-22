# Driving the app, and proving what it did

Written 2026-12-21. It proposes how a session — the owner's orchestrating session, or a cheap
model taking one task — gets the app to do something, sees what happened, and checks the
behaviour is what was expected. It is the owner's ask of 2026-12-21, made after the design-loop
path would not run on the local model: the model-side work (the prompts, the local-model
harness) was set aside, and the work moved to the app's own proof.

Not normative. `specs/04-server.md` (§2.5 the log, §2.6 the events, §4 the tests) and
`specs/05-inference.md` are. It resolves with `2026-12-18-first-loop-tasks.md` (the wave
method) and `2026-12-15-mvp.md` (the path this note would prove).

## What the owner asked for

- a door to instruct an agent "do xyz in the app", and whether Playwright is that door;
- to see what happened, without starting anything by hand beside the app;
- for a coding agent to check the behaviour is as expected, from high-level integration tests,
  as part of the green light;
- and, said plainly: the app needs the infrastructure such tests rest on before they can exist.

## What is already here

**The doors.**

- **The protocol.** `127.0.0.1:1421`: intents go down, whole views come up, an event says when a
  view changed. Every type is written once in Rust and generated into TypeScript, so a screen
  cannot drift (`C-generated-types`). The server's tests already drive the app this way:
  `crates/server/tests/common/desk.rs` and the tests over it — `door.rs`, `http.rs`,
  `three_turns.rs`, `trace.rs`, `weave_runs.rs`, `card_maker_host.rs`.
- **Playwright.** `app/screens/e2e/page.spec.ts` builds the screens and starts a real hub
  (`e2e/instance.ts`), then drives the real page in a real browser: the token, the session
  cookie, the stream of views, the nav.
- **The shell's own commands.** `app/src-tauri/tests/ipc.rs` runs the shell's two commands over
  a real core on Tauri's mock runtime; `page.rs` holds the shell's fallback page as a snapshot.

**What the app already says about itself.**

- **The log** (`--log error|warn|info|verbose`, stderr and a file a day in `logs/`). The event
  names, levels and fields are `LOG-*` in `specs/04-server.md` §2.5, the event table is §2.6, and
  a test holds the table to the events the code writes (`PROG-tests-events`). The level contract
  is pinned by a table, `crates/server/tests/levels.csv`: `error` → `fault`; `info` → `host.ready`
  `fault`; `verbose` → `question.asked` as well; `--network` adds `net.request.sent`.
- **The trace** (`--trace events`), held as baselines in `crates/server/tests/trace_baselines.rs`
  with the run-to-run parts — time, file, line, durations, trace ids — normalised away.
- **The tape** (`--tape`, the `tape.started` event of §2.6): everything that crosses the service's
  edge — each event, each call through a port with its answer, each view. Replayable:
  `crates/server/tests/tapes.rs`.
- **A recorder for the model boundary**, for tests alone: `crates/inference/src/wire/recorded.rs`,
  with recordings under `crates/inference/tests/recordings/`.

**How a run is started from a terminal.** `cargo xtask live` runs the hub with no window;
`cargo xtask app` builds and runs the shell. `cargo xtask check` is the green light: nextest over
the workspace, plus the mutation run (`PROG-tests-mutation`).

## The three doors, and which one is for what

| door | what it drives | reach for it when |
|---|---|---|
| the protocol | the app, no window, no browser | the behaviour is the thing: "do xyz in the app", then read what happened |
| Playwright | the real page in a real browser, against a real hub | the page is the thing |
| the shell's IPC | the shell's two commands, over a real core | the shell is the thing |

So Playwright is a door, and it is already built — but it is not the door for "do xyz in the app".
For behaviour, the protocol is the door: it is the same edge the app's own screens use, it needs
no window, and a cheap model can drive it from a Rust test or a script.

## What is missing

1. **No fixture.** Every test hand-rolls the hub's start and its token
   (`crates/server/tests/common/desk.rs` is the nearest thing). Nothing hands a caller a running
   app, a client for it, and readers for the log, the trace and the tape in one move.
2. **The model boundary is not recorded by the running app.** It is recorded for tests. The log
   never holds a body (`LOG-network-clean`), so this has to be its own artifact, beside the tape.
   Today the only way to see the whole context is to stand a proxy in front of the model and point
   `OLLAMA_HOST` at it — which the owner has said plainly he will not do by hand.
3. **Nothing reads a run as a story.** What happened is reassembled by hand from the log, the
   trace and the tape. There is no tool that says, in one place, what the person said, what the
   card became, what the weave did, and whether the change was accepted.
4. **The path is not in the green light.** `crates/server/tests/card_with_ollama.rs` is
   `#[ignore]`d, the weave path has no required check, and CI has no GPU — so "the loop still
   works" is never proved before a merge.

## The proposal

### 1. The app records the model boundary, itself

One flag on the hub and on the app, name to settle (`--record-context DIR`): each model request
and its answer, whole, one file for each run under the data folder — the model, the messages, the
tool schemas, the answer, the time. Off by default. Never a line in the log; a separate folder,
as the tape is separate. The mechanism already exists for tests
(`crates/inference/src/wire/recorded.rs`); this gives it a home in the running app.

`LOG-contract` and `PROG-tests-events` decide the paperwork: the new ids sit beside `LOG-*` in
`specs/04-server.md`, and the event that says a recording began takes a row in §2.6, both in the
same commit as the code.

The owner's rule, kept: **no sidecar.** The app records it, or the app does not need it.

### 2. A fixture

`crates/testkit` gains an app-level fixture: it starts the hub with a named model, a working
folder, a data folder and a tape (and the shell, when the test asks), and hands back the protocol
client, the token, and readers for the log, the trace and the tape. The model boundary is served
from a recording, so a test of the app's own behaviour needs no model and no network. One call,
the same plumbing for every test — and for every agent, which is the point.

### 3. A story reader

`cargo xtask story <tape> [--json]` reads a tape and prints the run's story, one line for each
step: what the person said; the card drafted, with its title, brief and weave; the card made
ready; the weave started; the record's rungs; the branch; the change landed or discarded; the
person's answer. It names only what the tape holds, and says so where the tape is silent — the
same discipline `LOG-words` keeps.

An agent's loop with it is three moves:

    act:    send the sentence over the protocol (or say it in the app), and wait
    read:   cargo xtask story DATA/tapes/000123 --json
    assert: the steps it expected, in order

### 4. The expected story: a spine, and an envelope

A model will not repeat a trajectory, so a single golden file either rots or gets weakened until
it proves nothing. The expected story is therefore two artifacts:

- **the spine** — the steps that must appear, in order, as assertions. For the design-loop story:
  one sentence → a card drafted with weave `design-loop` → the card made ready → the weave
  started → the record reached a finished state → a branch was made → the change landed → the
  person accepted. It is a spec of behaviour, not a recording, and it is handed to whoever takes
  the work **before they start** — that is the owner's question answered: yes, give them the
  expected story first.
- **the envelope** — what legitimately varies: how many exploratory calls, how many seconds, how
  many tokens. Kept as a baseline with a range (the T7 run, for instance: 116 of 120 card-makes
  under 11 s), never as an equality.

A run must match the spine exactly, and stay inside the envelope.

### 5. The green light, in two tiers

- **required in CI, deterministic:** replay a recorded model boundary, run the app's own code
  live against it, assert the spine. No GPU, no key, no network. This is the one that can
  actually block a merge.
- **required on this desk before merge:** the same spine against the real local model, run N
  times, gated on a pass rate and the envelope — not in CI, because CI has no GPU.
- **what a person reviews in a pull request:** the recording's diff, beside the diff of whatever
  changed the prompt or the tools.
- **where the line is drawn is a measurement, not a taste.** Taken on one pull request's run,
  2026-12-21: the `Test` step was 1m36s on Linux, 11m07s on Windows, and 7m40s on macOS for the
  same tests, and one macOS job was abandoned rather than run. What costs is what spawns a
  process — the sandbox, a card's scripts, git, `stol` — and that is the tier that leaves pull
  request CI for the desk. GitHub will not run every end-to-end test on every system, and it
  should not be asked to.

## What other projects do, so the shapes are not invented here

Read 2026-12-21. Five practices, and they agree with each other.

- **Record and replay at the non-deterministic boundary.** Record the real model calls once,
  commit them, replay in CI with no key and no network. The request is matched, so a changed
  prompt or tool schema makes the recording *stale* and fails with a diff — deliberately, because
  that is the change a person must review. Secrets are redacted before writing, the model version
  is pinned, and recordings carry an expiry so they cannot drift away unnoticed. (agentverify,
  retake, agent-replay, agent-flight-recorder, kinescope; Docker's cagent session recording;
  *agrepl*, arXiv 2607.16200.)
- **Assert on the trajectory, not the prose.** Score the tool calls and the order they came in.
  Google Cloud's eval write-up is blunt that a judge grades the closing pitch unless it is given
  the raw trajectory; Google's ADK scores `tool_trajectory_avg_score`; WSO2's grader table says use
  a code-based check wherever the rule can be stated. This is exactly the tape.
- **Cut-point replay.** Serve the *model* boundary from a recording while running your own new
  code live against it, so a recorded run becomes a regression test of a code change. (Chronicle,
  arXiv 2609.20625.) Thread-flow's shape fits this closely: one non-deterministic boundary (the
  model) and everything else — cards, weaves, branches, acceptance — is the app's own code.
- **Statistics, not equality, for what truly varies.** Run each scenario N times; compare against
  a baseline; gate on "finished above a threshold, with no material rise in retries, steps or
  cost" rather than on a yes or no. (CircleCI on agent experience; MLflow on continuous
  evaluation.)
- **Judge only what a rule cannot check, and calibrate the judge.** LLM-as-judge for the
  subjective dimension, aligned against a person's labels before it is trusted; never for
  something a rule already decides.

The useful part for thread-flow: the substrate is already here, at the wrong boundary. The tape
*is* the recording, `tapes.rs` already replays it, and `trace_baselines.rs` already separates
signal from noise (time, line, duration, ids). What is missing is the model boundary, the story,
and the two tiers.

## What the desk turned up, 2026-12-21

Driving the app on this desk found the gap the task `A7` below answers, and it is worth writing
down because it cost an hour: Ollama loads a model at a context of its own choosing (4096 on the
build here), `context_from: ollama-loaded` reads *that*, and the card maker's own instructions plus
its eight tool schemas already fill it — so the room computes as zero and every sentence is
refused before any model call, with the words "the conversation is about N tokens, more than the
0 this model reads beside its instructions and room for its answer". Nothing names the real cause.
A derived Ollama model with `PARAMETER num_ctx` did not lift it on Ollama 0.40.25; the server's
`OLLAMA_CONTEXT_LENGTH` did. The desk's `tools/ollama-host.bat` now sets it to 32768, which is a
workaround, not an answer: the app still neither knows nor checks the number.

## The tasks

Sized XS and XXS, in waves, each self-contained enough for a cheap model. A lane a task comes from
is named. `cargo xtask test` on this machine is Windows.

### Wave 1, in parallel

| # | size | lane | task |
|---|---|---|---|
| `A1` | XS | `app-tests` | **Verify what the tape already holds for a story, or name the gap.** Read `crates/server/src/tapes.rs`, `crates/server/tests/tapes.rs`, and one tape under a data folder (start the hub with `--tape`, send one `say` intent over the protocol, and stop — `crates/server/tests/common/desk.rs` shows how). For each step of the spine in section 4, say whether the tape can prove it and with what: the person's words, the drafted card and its weave, the readiness, the weave's start, the record's state, the branch, the landed change, the acceptance. Output is a written list in the task's report, and any step the tape cannot prove named with the event or call that would be needed. No code. |
| `A2` | S | `app-tests` | **Write the app-level fixture.** In `crates/testkit`, add a fixture that starts the hub (`thread_flow_server`) over a named model, a working folder, a data folder and a tape, and hands back: the protocol client, the token, a reader for the log, a reader for the trace, and a reader for the tape. Read `crates/server/tests/common/desk.rs` and `crates/testkit/src/program.rs`, `scenario.rs`, `shown.rs` first, and follow what they already do rather than inventing a shape. Acceptance: `cargo test -p thread-flow-testkit` passes, and one new test in the fixture starts a hub, sends a `say` intent, and reads the tape back. Do not change any existing test's behaviour. |

### Wave 2, after A1

| # | size | lane | task |
|---|---|---|---|
| `A3` | S | `app-tests` | **The app records the model boundary.** Add the flag of section 1: off by default, one file for each run under the data folder, holding each model request and its answer whole (model, messages, tools, answer, times). The mechanism is `crates/inference/src/wire/recorded.rs` — make it a home in the running app (`crates/server/src/run.rs`, `crates/server/src/args.rs`, `crates/server/src/log.rs` is *not* the place: `LOG-network-clean` holds). Same commit: the new spec ids beside `LOG-*` in `specs/04-server.md`, the row in §2.6 for the event that says a recording began, and the test that holds the table (`PROG-tests-events`). Acceptance: `cargo xtask test server inference` green, and a manual run of `cargo xtask live --record-context <dir>` writes one file that holds a whole request. |
| `A4` | S | `app-tests` | **The story reader.** `cargo xtask story <tape> [--json]`: read a tape and print the run's story, one line for each step, JSON with `--json`. Name only what the tape holds; where it is silent, say so. Read `crates/server/src/tapes.rs` for the tape's shape and `crates/xtask/src/` for how a subcommand is added and tested (`crates/xtask/tests/live.rs`). Acceptance: a test over a kept tape prints the story, and the JSON's steps are asserted; `cargo test -p xtask` green. |

### Wave 2b: `A8` waits on nothing, so it runs beside `A3` and `A4`; `A5` and `A6` wait on it

| # | size | lane | task |
|---|---|---|---|
| `A5` | XS | `app-tests` | **The spine of the design-loop story, as a test.** Waits on `A8`: the tape cannot hold a weave's start or its record until the weave port is on it. Using A2's fixture and A3's recording: replay a recorded run of one sentence through the design loop, run the app's own code live, and assert the spine of section 4 in order. The recording is made once on this desk with the app and committed beside the test — and made with a **real** weave adapter in place, never the taped session's own recorder: that one wraps `NotWired`, so every call it records is a refusal, the card's send fails, no wait is entered and no read follows. The tape A8 added is hand-written for exactly this reason. Acceptance: the test fails when one step of the spine is removed from the recording's expectation and passes otherwise; `cargo xtask test server testkit` green. |
| `A6` | S | `app-tests` | **The two tiers, for the whole suite.** Measured 2026-12-21 on one pull request: the `Test` step is 1m36s on Linux and 11m07s on Windows for the same tests, macOS takes 7m40s, and one macOS job was *abandoned* rather than run — because the tests that spawn a process (the sandbox, a card's scripts, git, `stol`) dominate everywhere but Linux. So the tier is not only about the model path: split the `Test` step into the tests that spawn nothing and the tests that do; put the replay-and-spine suite of section 5 in the first; keep in CI only what is deterministic and cheap, with the heavy tier on the desk at a pass rate and its thresholds written down. Acceptance: `cargo xtask check` runs the CI tier; a branch with a deliberately broken spine fails it; the desk tier is named in `TESTING.md`; and each system's job reports the two parts of `Test` separately. |
| `A9` | XS | `app-tests` | **Measure the suite, so the split is by data and not by feeling.** For a green run, take each step's times from the GitHub API (each step has `started_at` and `completed_at`) and the slowest tests from nextest's own timings, and write them into `TESTING.md`: the step, the system, the seconds, and the count of tests that spawn a process against the count that do not. Output is the numbers, not a change: `A6` decides the split from them. |
| `A8` | S | `app-tests` | **The weave port on the tape.** A session that keeps a tape can run no weave at all: `Ports` (`crates/service/src/core.rs:241`) has no `weave` field, `Core::new` holds `NotWired` (`core.rs:647`; `crates/service/src/weaves.rs:673`, "item T10"), and `crates/server/src/tapes.rs` gives a taped session no adapter — so no `weave.post` and no `weave.read` ever reaches a tape, and a replay could not answer one. Found by `A1` on 2026-12-21; it is why `A5` waits. Give the tape a weave: a `weave` on `Ports` (or a setter beside the one that takes `free_port`), and a recording adapter beside the other taped ports, so every call through the weave port lands on the tape with its answer, exactly as the other ports do. Read `crates/server/src/tapes.rs` in full first, and `crates/server/tests/tapes.rs` for how a replay is held to its recording. Do not wire a real weave, do not change `NotWired`'s refusals, and do not change what the other ports record. Acceptance: `cargo xtask test server service` green; a tape made over a card that waits holds a `weave.post` with its answer and a `weave.read`, and `crates/server/tests/tapes.rs` replays it. |

### Wave 4, its own lane, nothing waits on it

| # | size | lane | task |
|---|---|---|---|
| `A7` | S | `local-model` | **The app knows the model's context length, and says so when it is too small.** Today the model door reads the context Ollama has *loaded* (`DOOR-reads`, `context_from: ollama-loaded` in `crates/inference/src/profiles/ollama.json`), sets nothing, and checks nothing — see "What the desk turned up" above for the failure this makes. Read `specs/05-inference.md` and `specs/13-model-door.md` (`DOOR-reads`), `crates/server/src/model_door.rs`, `crates/server/src/run.rs` (the warm-up and the room check), `crates/inference/src/profiles/ollama.json`, and `crates/service/src/context.rs` (where the room is computed). Then: (a) read the model's own declared context length as well as the loaded instance's — Ollama's `/api/show` reports the model's context length, and `/api/ps` reports what is loaded; (b) check it at the start, once, not once for each sentence: if the context a run would get is less than what the run needs, say so before the person's first sentence, naming the model, the context read, and what it needs; (c) where the door can set the context it needs, set it — and where it cannot, say what to set. Write the spec text in the same commit, beside `DOOR-reads`. Acceptance: with a model loaded at a context below what the card maker needs, the hub names it at the start and a test holds that; with a model that reads enough, nothing changes; `cargo xtask test server inference service` green. Do not hard-code a number, do not change the profile's keep-alive, and do not make the check per-sentence. |

## Results

### Wave 1

`A1` — done, no code. Against the eight steps of the spine in section 4: **1, 2, 3, 6, 7 and 8 are
provable from what the tape already holds** — the words from the `say` intent's `text`; the title,
brief and weave from `store.append`'s `change.retitle.what`, `change.brief.brief`, and the
`weave-first-N` setting (or the view's `first.weave`); readiness from `change.give-to`/`change.make`
or the view's `state`; the branch from `forge.push` keyed `branch`; the landing from
`source.land`/`source.discard` or the `source.landed`/`source.discarded` events; acceptance from the
`move` intent with `action: accept`. **Steps 4 and 5 cannot** — the weave started, and the record
reached a resting state — and for a structural reason, not a missing field: `Ports`
(`crates/service/src/core.rs:241`) has no `weave` at all, `Core::new` holds `NotWired`
(`core.rs:647`), and a session that keeps a tape is given no adapter, so no `weave.post` and no
`weave.read` can be taped and a replay could not answer one. A taped session cannot run a weave.
That is task `A8`. The two tapes read (000004, 000006) are card-maker runs that never finished, so
they prove step 1 and the view's shape alone.

`A2` — done. `crates/testkit/src/hub.rs`: `Hub::start(model, folder, data)`, over the hub's own
composition root with no listener, handing back `client()`, `token()`, `log()`, `trace()`,
`tape()` and `tape_path()`; proven by `crates/testkit/tests/hub.rs`, which starts a hub, sends a
`say`, polls the turn onto the tape, and asserts the intent's text and the model the settings
name. `thread-flow-testkit` passes 149 tests; the service is unaffected. Pull request #106.

### Wave 2

`A3` — done. `--record-context DIR`, off by default, writes one file for each run into `DIR`,
numbered on from the files already there; a line for each model request and its answer, whole. The
shell reads `THREAD_FLOW_RECORD_CONTEXT`, and `cargo xtask live|app --record-context DIR` forwards
it. The mechanism is `thread_flow_inference::Recording` wrapped around the transport the model door
already sends through — no proxy, nothing beside the app. Spec in the same commit: `RECORD-flag`,
`RECORD-whole`, `RECORD-not-log`, `RECORD-folder` in a new section 2.5b, the options-table row, and
the `context.started` row in section 2.6. A run against the local Ollama wrote one file holding a
whole request and its answer. Pull request #110.

`A4` — done. `cargo xtask story <tape> [--json]` prints the run's story, a line for each step, and
the same as JSON. It reads six of the eight steps of section 4 — `said`, `drafted`, `ready`,
`branch`, `landed`, `accepted` — and says plainly that it cannot read the other two, the weave's
start and its record, until `A8` lands. `cargo test -p xtask`: 138 tests. Pull request #108, merged.

`A8` — done. The weave arrives through the existing `Core::set_weave`, so `Ports` is untouched: the
taping path sets `TapedWeave::new(tape, Some(NotWired))`, which records the port's refusal, and
`TapeDeck::play` sets `TapedWeave::new(deck, None)`, which answers from the recording. A tape over
a card that waits now holds `weave.weave`, `weave.post` with its answer, and `weave.read`, and the
committed fixture `crates/server/tests/tapes/weave-wait/tape.jsonl` replays to its recording.
Pull request #109 — red in CI on the Linux and macOS legs, under diagnosis; not merged.

## Questions still open

- The flag's name: settled by `A3` as `--record-context DIR`, its own option rather than a switch
  under `--tape` — the two are siblings but separate files.
- Whether a recording belongs under the data folder beside `tapes/`, or in it.
- Whether the shell's window is ever driven as a window (a WebView2 driver), or whether the page
  served by the shell and driven by Playwright is the app for every test that matters. This note
  assumes the latter and does not settle it.
- The spine's exact steps, which A1 settles against what the tape can actually prove.
- Whether the envelope's thresholds live in the repo or per desk.

## What this note does not settle

- It writes no spec text. The ids it wants (`RECORD-*` beside `LOG-*`, a row in §2.6) are named,
  not written; A3 writes them.
- It does not fix the story's output format beyond "one line a step, and the same as JSON".
- It does not decide whether the desk tier gates a merge on this desk or only reports.
