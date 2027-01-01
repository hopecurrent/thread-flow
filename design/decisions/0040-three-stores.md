# 0040. Three stores

- Status Accepted
- Date 2026-12-23
- Affects the store port, persistence, the data model, and the architecture document

## Context

The current design has one SQLite store for entries, settings, resources, sessions, and artifacts
(`crates/ports/src/store.rs`, one trait, one implementation). The new design (2026-12-23) separates
three concerns: process versioning, execution telemetry, and the workspace with its canon records.
Keeping them in one store conflates versioning (branching, diffing) with record-keeping (the ledger)
with audit (immutable event streams), and forces every one of them through the same schema and the
same migration path.

## Decision

Thread Flow uses three stores with separate responsibilities.

1. **Process Versioning, in embedded git.** Weave definitions and prompt templates live as plain text
   in a git repository the app manages. Branching, diffing, and forking workflows all go through
   git. This store is never queried by the app as a database; the app reads files from it at a
   revision.

2. **Execution Telemetry, in an append-only analytical SQL store.** Raw CloudEvents and full state traces for
   every run, written once, and never updated. The seam is an append-only event log with a typed
   schema. It starts as SQLite now, behind that seam, so it can move to ClickHouse or DuckDB later
   without touching the workspace data.

3. **Workspace and polyglot canon, in SQLite with typed pointers.** The app's primary system of record:
   workspaces, conversation threads, candidate runs, and typed pointers to canon artifacts. A
   pointer carries an open, extensible type tag (canon can be anything) and a location. The store
   holds pointers, not the artifacts themselves.

## Consequences

- `crates/ports/src/store.rs` splits along these lines. The workspace store keeps the ledger,
  resources, and pointers. Embedded git replaces the weave-document part of the current store.
  Telemetry becomes a port of its own with an append-only contract.
- The current monolithic SQLite schema shrinks. Migrations affect only the workspace store.
- The app can drop, rebuild, or switch telemetry behind the same append-only seam without touching
  the workspace data.
- A weave's own repository lives under the app's data folder. The app never versions its own source
  tree this way; the embedded git is for weaves only.
- A fork is a git branch, nothing more. The app keeps no fork lineage of its own; a weave's history
  lives in the weave's git repository.

## Alternatives considered

- **Keep one store and add columns for the new concerns.** Rejected: versioning through SQLite blobs
  cannot diff or branch, and telemetry mixed with the ledger makes the ledger's migrations carry
  audit data that must stay immutable.
- **Defer the split until the translation layer and output contracts exist.** Rejected: the
  split is independent of those. A store split now means new work writes to the right store from its
  first commit; deferring it means more code to move later.
