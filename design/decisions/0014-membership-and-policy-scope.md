# 0014. Membership and policy scope

- Status: Accepted
- Date: 2026-11-27
- Supersedes: 0008 in part (membership, ownership, and policy order)
- Affects: domain, persistence, service
- Specs: `specs/01-domain.md`, `specs/03-service.md`, `specs/06-resources.md`

## Context

ADR 0008 makes the workspace the unit of isolation. It does not say who may belong to one, who owns
a record inside one, or which rule wins when two scopes speak. `design/glossary.md` already says a
person may belong to many workspaces; this records that as a decision and gives the ownership and
policy order.

## Decision

- **Membership.** A person may belong to **many workspaces**. Membership is a record, not a
  property of the store.
- **Ownership.** A record inside a workspace is **owned by the workspace**; the person is the
  writer. Moving a record between workspaces is a workspace operation, not a person's edit.
- **Policy order.** Policy is inherited: the **workspace** first, then the scope more proximal to
  the operation (the task or the character). Where both speak, the more proximal rule wins.
- **Organization layer.** An organization may later group workspaces for billing and policy. It is
  not built now and does not change the order above.

## Consequences

- The store carries a workspace boundary and a member list from the first schema.
- An entry records its writer, but its owner is its workspace. A query that forgets the workspace
  boundary is a leak.
- A policy check walks workspace then proximal scope; the most proximal rule that speaks decides.
- Billing, if it is ever per workspace, keys off the workspace, not the person.

## Alternatives considered

- **One workspace per person.** Rejected: sharing is the product.
- **The writer owns the record.** Rejected: it breaks when the writer leaves the workspace.
- **Proximal scope first, workspace as a default.** Rejected: it lets a task override a workspace
  rule meant to hold everywhere in it.

## Open

- Whether an entry may belong to an **organization** rather than a workspace. The owner expects it
  may, especially when workspaces share a database; it is deferred until there is evidence and a
  worked pros/cons, not decided here.
- The policy language and rule syntax.
- Whether the member list holds roles, or only people.
