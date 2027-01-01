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

**What the business sells.** Three things. The first, the **harness**, holds a card, a character, a
person, and stol, and it talks to a person a little before it lets them go on with their day, more
voice than text. The second, the **community pool of weaves**, spares a person the annoyance of
designing a weave, because taking one from the pool does that instead. The third, a **shared cache**
that the business keeps, holds the valid paths through a weave and the common mistakes agents make,
especially the silly gotchas an agent forgets, such as a new quirk in a browser or a UI framework.
The three together aim at frontier-shaped work from cheap models, since a person who pays for Claude
or OpenAI's best plan pays ten to twenty times more to ramp up on a market such as OpenRouter.

**A weave carries the work, and it learns.** Every agent action goes through a weave. A weave guides
and guards whatever annoying workflow the person does, and it adapts to the job as the person works.
On a run that succeeds, the transcript and the weave's states show how the model broke the problem
down, and the program encodes those churny thinking steps roughly as flowcharts. A weave carries no
personal or device information, though the APIs it calls and the scripts it runs tell a reader a lot.

**A cache entry is one of three things.** A **fact**, such as a browser quirk, which ties to no
weave. A **path**, a state sequence that worked. And the **model's breakdown**, which travels
inside the path. Because a fact ties to no weave and a path does, the cache holds two stores, so a
fact can travel safely, and a path leaves when the weave's version changes.

**What never enters the cache.** No data from a transcript and no literal from a run reaches the
servers. Nothing enters as plain text until the program strips and cleans it. An entry carries only
names the weave already publishes, such as a state, a way out, and a state's reason, plus numbers.
An entry reads "from state A, the way out to B worked, twelve times", and it never says what the
work was. An entry reveals only the weave, which everyone already has. The design makes no
guarantee about privacy under surveillance.

**The policy this changes.** A shared cache crosses from one person's data to another's, which is
the point of it. It changes two accepted policies, `policies/security.md` ("local only, never
telemetry") and `policies/data.md` ("no automatic cross-workspace query"). The business has built
none of this yet. Two things stay undecided. Whether a weave's ways out stay labelled or may turn
probabilistic; and whether the cache holds two stores or one.

## 2. Context and scope

Outside Thread Flow:

- the person, through the screens and the keyboard
- model providers, over OpenAI-compatible endpoints
- the operating system's key store, file system, notifications, and clock
- weaves that live in their own repositories (ADR 0037)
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
   cards when a run needs human input or review.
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
5. The app proposes an action that needs approval (sending, writing outside the working folder).
   Person approves or refuses.
6. The app records the task and its artifacts. Attention shows what needs the person next.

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
The app proposes or refuses these by default: sending, spending, writing outside the working
folder, and promoting to canon. The permission check happens before the action.

**Secrets.** A provider profile names a key reference, not the key. The target is the operating
system's key store.

**Audit.** Every promotion to canon, every side effect, every refusal, and every model call leaves a
record. The record names the task, resource, provider, and time.

**Sessions.** A character owns its session. A cloned character starts with an empty session.

**Cost.** The app records each model request against the task and the character.

**Local-first.** The person's records live on their device. The app runs with no network except the
model endpoints and adapters the person configured.

## 8. What stays from the current architecture

- The task ledger, commitments, moves, and readiness (`crates/domain`)
- The character runtime, holding sessions, tools, permissions, and the model door (`crates/inference`,
  `crates/service`)
- The resource registry, holding provider profiles, character specs, templates, and roles
- The screens and shell (Tauri 2, React screens, the hub)
- The ports, one trait per outside thing, each named for what it answers (ADR 0009)
- The weave seam (`crates/ports/src/weave.rs`): start, stop, read a record, wait on one
- The accept's guarantee: a promotion requires a fresh green check for that sha (ADR 0034)

## 9. Risks

- **The translation layer may over-author.** An agent that authors weaves from natural language can
  produce valid weaves that do the wrong thing.  `stol check` confirms the structure; the weave's own
  cases check behaviour. Both must pass before a weave runs.
- **Three stores mean three migration paths.** A weave's git repository, the telemetry log, and the
  workspace store each carry their own schema. A change to one must not break the others.
- **The candidate/canon separation depends on the weave declaring output types correctly.** A weave
  that declares no output, or the wrong output, produces no preview card, and no promotion path.
- **A model provider change under a run.** A model call keeps the profile it started with; the next
  call reads the registry again.
- **Keys in logs.** Keep them out of traces, telemetry, sessions, and model context.
