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
audit. Stored separately from app state. Which SQL dialect (SQLite, ClickHouse, DuckDB) stays open
here. The seam is an append-only event log with a typed schema.

**App & Canon Record (SQLite).** The primary system of record. Tracks workspaces, fork lineage,
conversation threads, candidate runs, and typed pointers to canon artifacts. A pointer carries a
type (text, binary, media, URL, external receipt) and the location of the artifact. The store holds
pointers, not the artifacts themselves.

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
4. **Promote to Canon.** Person or parent orchestrator approves a candidate. The host locks its
   reference in SQLite as canon and executes any final real-world side effect.

## Candidate and canon

A weave at a terminal state produces a **candidate**: a typed artifact proposal (a file patch, an
email draft, a media file) with its schema declared by the weave. The weave never writes
irreversibly; it only proposes. The host executor decides whether to promote the candidate to
**canon**, and only at promotion does any side effect run (writing to disk, sending email). This
separation makes forking, replay, and comparison zero-friction and safe.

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
weaves, fork them, and map natural-language feedback into state transitions. Every weave authored
this way is validated by `stol check`. The card maker role still belongs to a character in the app:
a card is still a conversation between person and character. The translation layer operates on
weaves and their states. Cards remain person-made.

## What this changes from the current design

- The product description shifts from "dispatcher over resources, email first channel" to
  "conversational workflow studio." The email path is one example workflow, not the defining channel.
- Storage moves from one SQLite store to three stores with separate responsibilities.
- Weaves gain typed output contracts and the candidate/canon distinction.
- The architecture document needs a rewrite. The current one describes the email-dispatcher era.
- The glossary gains two nouns and their rows.

## Decisions this design needs

1. Candidate and canon defined and recorded (ADR 0039). Done alongside this note.
2. The three stores split decided (ADR 0040). Done alongside this note.
3. The telemetry store's SQL dialect stays deferred. The seam is an append-only event log; the
   implementation choice between SQLite, ClickHouse, and DuckDB does not block the rest.
4. The weave output contract. Each weave declares which typed artifact it produces at each terminal
   state. The shape of that declaration belongs to stol's weavecode schema, not to this app.
5. The translation layer's boundary with the card maker: what the agent authors vs. what stays a
   conversation in the app. Stated in the preceding section; needs a test that holds it.
6. The typed pointer schema for the polyglot canon store. The shape: a type enum (text, binary,
   media, URL, external receipt) plus a location.
7. Whether a person can promote a candidate from the UI directly, or only through the card maker.
   Not decided here.

## What this note does not settle

- The telemetry store's SQL dialect.
- The weave output contract's exact schema. That lives in stol's domain.
- The UI's exact component tree.
- Whether the shell on mobile runs the same Tauri host or a lighter projection.
