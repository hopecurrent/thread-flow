# The design, 2026-12-23

Date: 2026-12-23

This note states the new design from the owner's description of 2026-12-23, as captured in
`tfdesign.txt` and `tfdesign2.txt` on his desktop. It names the layers, the lifecycle, and the
decisions it still needs. It resolves with ADRs 0034, 0036, 0037, and 0038.

## The product

Thread Flow is a local-first, conversational workflow studio. A person describes work in plain
language or shorthand; agents translate that into weaves, run them, and surface typed candidate
artifacts for approval. Underneath sits an invisible state machine (stol) that enforces valid
transitions, versioning, and audit. The surface stays calm: a conversational stream, a command
palette, and artifact preview cards. No node graphs, no dense tables, no configuration forms.

## The architecture, in seven layers

**Execution & Guardrail Kernel (stol).** Reads declarative weaves, holds active records, executes
single-step tool or HTTP calls per state, and strictly enforces valid transitions. The runtime
kernel.

**Process Versioning (Embedded Git).** Versions weaves and their prompt templates as plain text.
Powers branching, diffing, and forking workflows. A weave's definitions live in their own git
repository; the app never holds a weave in its source tree (ADR 0037).

**Run Telemetry (Analytical SQL).** Append-only CloudEvents and full state traces for debugging and
audit. Stored separately from app state. Starts as SQLite behind an append-only seam, so the dialect
can move to ClickHouse or DuckDB later without touching anything else.

**App & Canon Record (SQLite).** The primary system of record. Tracks workspaces, conversation
threads, candidate runs, and typed pointers to canon artifacts. A pointer carries an open, extensible
type tag (canon can be anything) and the location of the artifact. The store holds pointers, not the
artifacts themselves.

**Host Shell (Tauri / Rust).** Runs natively on a laptop. Spawns stol processes, manages local
filesystem access, catches CloudEvents, and pushes real-time updates to the frontend over IPC. No
extra web server required.

**Agent Bridge (LLM Structured Outputs).** Translates natural language into validated weaves, forks
workflows, and maps conversational feedback into state transitions. Every weave it authors passes
`stol check` before running. It is a layer, not a role: it sits between the person and the state
machine and handles the mechanical translation. A card is still the person's to make.

**Presentation (React + Minimal Primitives).** Renders only what requires attention: a
conversational stream, a command palette, and deterministic preview cards tailored to each weave's
declared output types. Uses restrained, accessible components.

## The lifecycle

1. **Ideate & Weave.** Person describes a goal in plain language. An agent compiles a weave with
   declared output types, validates it with `stol check`, commits it to git, and summarizes the
   guardrails.
2. **Run & Triage.** Records move through states in the background. The UI surfaces clean artifact
   preview cards only when human input or review is needed.
3. **Fork & Iterate.** Person critiques a run or invokes a shorthand. The host forks the weave in
   git and replays the input record to produce new candidate outputs.
4. **Promote to Canon.** Person approves a candidate directly, or through a character, a role, or
   the card maker. The host locks its reference in SQLite as canon and executes any final real-world
   side effect.

## Candidate and canon

A weave at a terminal state produces a **candidate**: a typed artifact proposal (a file patch, an
email draft, a media file) with its schema declared by the weave. The weave never writes
irreversibly; it only proposes. The host executor decides whether to promote the candidate to
**canon**, and only at promotion does any side effect run (writing to disk, sending email). A person
can promote directly from the UI or through the card maker, whichever is easier.

A candidate has no lifecycle of its own. A candidate no one promotes simply sits where the run left
it, in a card or wherever it ended up. If a weave does not promote its own output, the person
chooses each time, or not. The app parses nothing (ADR 0037); it stores the pointer and never reads
the artifact to judge it. A fork is a git branch in the weave's own repository, and the app keeps no
separate fork lineage.

## The five nouns, extended to seven

ADR 0036 named five nouns: character, weave, card, knowledge, and adapter. The new design adds **candidate**
and **canon**. A candidate is what a weave produces; canon is the candidate a person promoted. They
sit beside the five rather than under any of them; a candidate is not a card, not a weave, and not
a knowledge artifact. ADR 0039 records the decision.

## The three-part storage

ADR 0040 records the decision. Embedded git versions weaves. An append-only analytical SQL store
holds telemetry. SQLite with typed pointers holds the workspace and canon records. The monolithic
store in `crates/ports/src/store.rs` splits along these lines.

## The translation layer

An explicit architectural layer, not a role. Agents use LLMs with structured outputs to author
weaves, fork them, and map natural-language feedback into state transitions. Its product is a
process: a weave, essentially a function call, made up of routines, checks, and patterns. Every
weave it authors passes `stol check`. The card maker role still belongs to a character in the app:
a card is still a conversation between person and character. The translation layer produces weaves
and never makes a card, which stays person-made.

## What this changes from the current design

- The product description shifts from "dispatcher over resources, email first channel" to
  "conversational workflow studio." The email path is one example workflow, not the defining channel.
- Storage moves from one SQLite store to three stores with separate responsibilities.
- Weaves gain typed output contracts and the candidate/canon distinction.
- The architecture document needs a rewrite. The current one describes the email-dispatcher era.
- The glossary gains two nouns and their rows.

## Decisions this design settled

1. Candidate and canon defined and recorded (ADR 0039).
2. The three stores split decided (ADR 0040).
3. Telemetry starts as SQLite, behind the append-only seam, so it can move to ClickHouse or DuckDB
   later without touching anything else.
4. The weave output contract lives in stol's weavecode schema, not this app. stol extends; this is a
   small extension, not a redesign.
5. The translation layer's product is a process: a weave, essentially a function call, made up of
   routines, checks, and patterns. It authors and forks weaves and never makes a card, which stays
   person-made.
6. The canon pointer's type is an open, extensible tag. Canon can be anything; the store holds the
   pointer and never reads the artifact.
7. A person promotes a candidate from the UI directly, or through the card maker, whichever is
   easier.
8. No fork lineage in the store. A fork is a git branch in the weave's own repository.
9. A candidate has no lifecycle. A candidate no one promotes simply sits where it ended up.

## What this note does not settle

- The weave output contract's exact shape, until stol extends its schema.
- The UI's exact component tree.
- Whether the shell on mobile runs the same Tauri host or a lighter projection.
