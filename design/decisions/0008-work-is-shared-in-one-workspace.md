# 0008. Work is shared in one workspace

- Status: Accepted
- Date: 2026-11-27
- Affects: task store, core, program, hub, resources, cast, screens, billing
- Specs: `specs/01-tasks.md`, `specs/04-the-program.md`, `specs/06-resources.md`
- Design: `design/notes/2026-11-27-workspaces-practices-and-governed-work.md`,
  `design/notes/2026-11-27-collaboration-challenges.md`

## Context

The store keeps one person's work in one SQLite file. That is the right shape for a personal
dispatcher. It is the wrong shape for a team, where many people share one body of work.

An earlier draft framed this as *tenancy*: a tenant as the unit of isolation, a person as the unit
of experience. That was the wrong word. "Tenant" is an infrastructure word. It inverts ownership —
the person becomes the tenant of rented infrastructure — and it contradicts "your agents, your
data." The product is not a landlord.

The real requirement is simpler. Many people work in one workspace. Isolation is between
workspaces, not between the people inside a workspace. A person may belong to many workspaces.

## Decision

A workspace is the container of a body of work: its tasks, resources, sessions, routines, policy,
and artifacts. Many people share one workspace. Isolation is between workspaces.

- A person may belong to many workspaces. A workspace may have many people.
- The store boundary is the workspace. The store port takes a workspace. No method reads or writes
  without one.
- The first adapter is one SQLite file per workspace. A hosted adapter may later use one database
  per workspace or row-level security in a shared database; the port does not change.
- A personal install is a workspace of one. It stays simple: one workspace, one file.
- The workspace registry is a record: each workspace's id, name, people, and limits.
- The "workspace" resource kind in ADR 0003 is renamed *folder*: a working folder, repository, or
  document set. This frees "workspace" for the container. The rename is a small change to ADR 0003
  and later code.
- There is no tenant layer. If an organization needs grouping above workspaces later, it is a new
  layer, not a rename.

The first release does not build a workspace admin UI or billing. It builds the boundary so that
adding them later is a new adapter and a new screen, not a rewrite.

## Consequences

- Every record carries a workspace id from the start. Slightly more code now.
- The single-user install stays simple: one workspace id, one file.
- Backup, restore, and deletion become per-workspace operations, which is what collaboration and
  compliance will ask for.
- The boundary is not authentication. Identity stays a bolt-on: a workspace id is not a person id,
  and the first release does not verify who is asking.
- The experience stays personal per person: each person has their own cards, attention, and
  sessions, even inside a shared workspace.

## Alternatives considered

- **Keep "tenant" as the word.** Rejected: wrong word, inverts ownership, contradicts the product.
- **Make the person the isolation unit.** Rejected: people collaborate; the workspace is the shared
  container, and isolation between workspaces is what protects teams and customers.
- **One workspace for everyone.** Rejected: workspaces isolate. A personal workspace and a
  corporate workspace must not mix.
- **Keep the "workspace" resource kind and use a different container word.** Rejected: "workspace"
  is the product word; the resource kind is the smaller rename.
