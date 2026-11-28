# 0013. Practices import into a workspace

- Status: Accepted
- Date: 2026-11-27
- Supersedes: 0008 in part (the container holds many practices)
- Affects: domain, persistence, service, screens
- Specs: `specs/01-domain.md`, `specs/03-service.md`, `specs/06-resources.md`

## Context

The workspaces note asks whether a practice instantiates as a workspace or imports into one. The
two answers give the data boundary different owners. If a practice instantiates a workspace, then
using a practice creates a container, and sharing a practice means handing over a container of
work. If a practice imports into a workspace, then a practice is a package of definitions and the
workspace stays the container.

The owner's answer is that a workspace holds many practices.

## Decision

A **workspace holds many practices**. A practice is **imported into an existing workspace**, not
instantiated as a new one. A practice is a **collection or sequence of routines** — a workflow —
generalised so it transfers to another workspace.

- Importing a practice adds its definitions: roles, routines, policy, required resources, and
  character templates. It moves no work and no people.
- The workspace is the data boundary. A practice carries no data, so sharing a practice shares
  definitions only.
- A person who wants a fresh boundary creates a **workspace** and imports the practices they want
  into it. The boundary is a workspace decision, never a side effect of using a practice.
- The same practice may be imported into more than one workspace; each import has its own policy
  and resource bindings.

## Consequences

- The store keeps a workspace boundary and a practice definition separately; a practice row names
  the workspace it is imported into.
- A practice is portable without its data, which is what makes it shareable.
- Billing and limits attach to the **workspace**, not to a practice. (See 0014.)
- Removing a practice from a workspace removes definitions, not the work already produced under
  them.

## Alternatives considered

- **A practice instantiates a workspace.** Rejected: sharing a practice would mean shipping a
  data container, and every practice would force a new boundary.
- **A practice is global and shared by reference.** Rejected: policy and resources bind per
  workspace, so the import must be per workspace.

## Open

- **Vocabulary, resolved (owner, 2026-11-27).** A practice **contains** routines; it is a
  collection or sequence of them (a workflow), generalised so it transfers to another workspace.
  `design/glossary.md` is authoritative and has been updated.
- Who owns a practice: the workspace that imported it, or the person who wrote it.
- Whether a practice can be exported from a workspace without its data, and in what manifest.
