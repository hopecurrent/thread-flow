# Architecture

Reworked 2026-12-23. This replaces the 2026-11-26 seed document entirely. The earlier version
described an email-first dispatcher; the new design describes a conversational workflow studio built
on an invisible state machine.

## 1. Goals and constraints

Thread Flow is a local-first, conversational workflow studio. A person describes work in plain
language or shorthand; agents translate that into weaves, run them safely, and surface typed
candidate artifacts for approval. An invisible state machine (stol) enforces valid transitions,
versioning, and audit underneath. The surface is calm: a conversational stream, a command palette,
and artifact preview cards.

Current constraints:

- The system runs locally on a laptop under a Tauri shell, with the person's records on their
  device.
- A weave lives in its own repository (ADR 0037). The app holds no weave of its own.
- The app owns the abilities and the records; a weave owns a process (ADR 0034).
- The design carries seven nouns (ADRs 0036, 0039): character, weave, card, knowledge, adapter,
  candidate, canon.
- The existing task ledger, run loop, permissions, screens, hub, and shell stay. The refactor is
  additive beside them.
- Storage splits into three stores per ADR 0040: embedded git for weaves, analytical SQL for
  telemetry, and SQLite with typed pointers for workspace and canon.

## 2. Context and scope

Outside Thread Flow:

- the person, through the screens and the keyboard
- model providers, over OpenAI-compatible endpoints
- the operating system's key store, file system, notifications, and clock
- weaves in their own repositories, local or remote
- email accounts, group chat, and other channels reached through adapters

Inside Thread Flow:

- the Tauri shell and React screens
- the server (HTTP and SSE for the screens)
- the service: tasks, commitments, runs, attention, the card ledger
- the agent bridge, which uses llm structured outputs to translate natural language into weaves and
  state transitions
- the canon store: workspace records, typed pointers to canon artifacts
- the telemetry store: append-only CloudEvents and state traces
- embedded git: weave definition versioning, branching, diffing
- the stol runtime kernel: state machine execution per weave
- the ports: model host, knowledge, store, files, runner, clock, notify, mail, place
- The character runtime, which holds sessions, tools, permissions, and cost records

## 3. The seven layers

| layer | role | mechanism | state |
|---|---|---|---|
| Execution & Guardrail Kernel | state transitions, guardrails, tool/HTTP calls per state | stol declarative state machine | built; `stol` binary pinned at v0.1.0-rc.3 |
| Process Versioning | branching, diffing, forking weaves | embedded git over `.stol.json` files | planned; current weaves sit in their own repos |
| Run Telemetry | raw CloudEvents and execution traces | append-only analytical SQL | planned; starts as SQLite, swappable seam |
| App & Canon Record | workspaces, candidates, polyglot canon pointers | SQLite with typed pointers | built for current store; split to three stores planned |
| Host Shell | local process orchestration and event piping | Tauri (Rust) IPC + filesystem | built; `cargo xtask app` runs the shell |
| Agent Bridge | NL-to-weave authoring and conversational transitions | LLM structured outputs + `stol check` | planned; card maker works today, translation layer is new |
| Presentation | conversational stream, /shorthand, artifact cards | React + restrained UI components | built; screens exist, preview cards are new |

## 4. Lifecycle

1. **Ideate & Weave.** Person describes a goal. An agent compiles it into a weave with declared
   output types, validates it with `stol check`, commits it to git, and summarizes the guardrails.
2. **Run & Triage.** Records move through states in the background. The UI surfaces artifact preview
   cards when human input or review is needed.
3. **Fork & Iterate.** Person critiques a run or invokes a shorthand. The host forks the weave in
   git and replays the input record against the fork.
4. **Promote to Canon.** Person approves a candidate. The host locks its typed pointer in SQLite as
   canon and executes the side effects the weave declared for its terminal state.

A weave never writes irreversibly. It produces candidates at terminal states. Only promotion to
canon triggers side effects. This makes forking, replay, and comparison safe.

## 5. Runtime view (the first path)

The current runtime path that exists and works:

1. Person opens the app. The hub starts, loads the store, registers resources, warms the model.
2. Person types a sentence. The card maker (a character with the card-maker role) proposes one or
   more cards.
3. Person edits and accepts a card. The dispatcher fills the doer slot through a strategy.
4. The character runs with its tool kit and session. It may read files, look up knowledge, and
   draft output.
5. Actions that need approval (sending, writing outside the working folder) are proposed. Person
   approves or refuses.
6. The task and its artifacts are recorded. Attention shows what needs the person next.

The new path the design adds (not yet built):

7. Person describes a goal to the agent bridge, which authors or forks a weave.
8. The weave runs through stol. Its terminal state produces candidate artifacts.
9. The UI surfaces candidate preview cards. Person approves, critiques, or replays.
10. Approval promotes the candidate to canon. The host executes the side effect and records the
    pointer.

## 6. The three-part storage

Per ADR 0040:

- **Embedded Git.** Weave definitions and prompt templates as plain text in a repository the app
  manages. Powers branching, diffing, and forking. Lives under the app's data folder.
- **Execution Telemetry.** Append-only CloudEvents and full state traces. Written once, never
  updated. The seam is a typed event log. Starts as SQLite; the seam lets it move to ClickHouse or
  DuckDB later.
- **Workspace & Canon.** SQLite with typed pointers. Tracks workspaces, conversation threads,
  candidate runs, and canon pointers. A pointer carries an open, extensible type tag (canon can be
  anything) and a location. A fork is a git branch; the app keeps no fork lineage of its own.

## 7. Crosscutting concepts

**Candidate and canon.** A weave proposes; the host decides. Candidates carry no side effect. Canon
carries exactly the side effects the weave declared. The promotion gate is the app's, not the
weave's (ADR 0039).

**Permissions.** A run uses the permissions of its character. Reading and drafting may run alone.
Sending, spending, writing outside the working folder, and promoting to canon are proposed or
refused by default. The permission check happens before the action.

**Secrets.** A provider profile names a key reference, not the key. The target is the operating
system's key store.

**Audit.** Every promotion to canon, every side effect, every refusal, and every model call leaves a
record. The record names the task, resource, provider, and time.

**Sessions.** A character owns its session. A cloned character starts with an empty session.

**Cost.** A model request is recorded against the task and the character.

**Local-first.** The person's records live on their device. The app runs with no network except the
model endpoints and adapters the person configured.

## 8. What stays from the current architecture

- The task ledger, commitments, moves, and readiness (`crates/domain`)
- The character runtime, holding sessions, tools, permissions, and the model door (`crates/inference`,
  `crates/service`)
- The resource registry: provider profiles, character specs, templates, and roles
- The screens and shell (Tauri 2, React screens, the hub)
- The ports, one trait per outside thing, each named for what it answers (ADR 0009)
- The weave seam (`crates/ports/src/weave.rs`): start, stop, read a record, wait on one
- The accept's guarantee: a promotion requires a fresh green check for that sha (ADR 0034)

## 9. Risks

- **The translation layer may over-author.** An agent that authors weaves from natural language can
  produce valid weaves that do the wrong thing.  `stol check` confirms the structure; the weave's own
  cases validate behaviour. Both must pass before a weave runs.
- **Three stores mean three migration paths.** A weave's git repository, the telemetry log, and the
  workspace store each carry their own schema. A change to one must not break the others.
- **The candidate/canon separation depends on the weave declaring output types correctly.** A weave
  that declares no output, or the wrong output, produces no preview card and no promotion path.
- **A model provider change under a run.** A model call keeps the profile it started with; the next
  call reads the registry again.
- **Keys in logs.** Keep them out of traces, telemetry, sessions, and model context.
