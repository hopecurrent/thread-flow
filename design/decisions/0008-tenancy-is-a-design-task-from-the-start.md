# 0008. Tenancy is a design task from the start

- Status: Accepted
- Date: 2026-11-27
- Affects: task store, core, program, hub, resources, cast, screens, billing
- Specs: `specs/01-tasks.md`, `specs/04-the-program.md`, `specs/06-resources.md`
- Design: `design/tenancy.md`

## Context

The store keeps one person's work in one SQLite file. That is the right shape for a personal
dispatcher. It is the wrong shape for a team or an enterprise, where one deployment serves many
people and their data must not mix.

This is not a small change. Making the system multi-tenant touches the store's schema and queries,
the core's ports and context, the hub's deployment, the protocol's requests, the resources'
ownership, the cast's, model table's, spend's, and memory's storage, the policy's and ledger's
storage, the screens' split, and the billing. The person running this called it a design task, and
possibly a rewrite. That is the right frame. The design is worked in `design/tenancy.md`.

The person who runs Thread Flow does not plan to own servers. Deployment will be rented: a managed
database, a managed host. That makes a per-tenant database or a row-level tenant boundary both
viable, and it makes the boundary a deployment choice rather than a hardware one.

## Decision

Tenancy is a first-class design task, started early. The unit of isolation is the tenant. The unit
of experience is the person. A tenant is a team or an organization; a person is a member with their
own dispatcher. The tenant shares resources, policy, cast, and budget. The person keeps their own
tasks, screen, and attention.

- Every stored record carries a tenant id: the task entries, the resources, the settings.
- The store port takes a tenant. No method reads or writes without one.
- The core and the hub carry the tenant from the request to the store. A request with no tenant is
  a single-user install, and it gets a fixed tenant id.
- The first adapter is one SQLite file per tenant. A hosted adapter may later use one database per
  tenant or row-level security in a shared database; the port does not change.
- The tenant registry is itself a resource. A tenant names its people, its cast, and its limits.
- The design doc works the ten challenges: store, hub, core, resources, agents and cast, policy and
  ledger, screens, deployment, billing, and data. It also names what rewrites and what stays.

The first release does not build a tenant admin UI or billing. It builds the boundary and the
design so that adding them later is a new adapter and a new screen, not a rewrite.

## Consequences

- Every query and migration carries a tenant id from the start. More code now, less rewrite later.
- The single-user install stays simple: one tenant id, one file.
- An enterprise deployment can isolate by database, which is the strongest isolation short of
  separate hardware.
- Backup, restore, and deletion become per-tenant operations, which is what compliance will ask
  for.
- The boundary is not authentication. Identity stays a bolt-on: a tenant id is not a user id, and
  the first release does not verify who is asking.
- The design task is larger than a flag. The store and the hub may be rewritten. The design doc
  names the parts.

## Alternatives considered

- **Add tenancy when the first enterprise customer arrives.** Rejected: the person running this
  said it must work from the start, and the rewrite is the expensive part.
- **Treat tenancy as a flag: add a tenant id and move on.** Rejected: the store's shape, the hub's
  deployment, the resources' ownership, the screens' split, and the billing all change. A flag
  would miss the design.
- **One shared database with a tenant column and no enforcement.** Rejected: a missing `WHERE` is a
  data leak. The port takes the tenant so the query cannot forget it.
- **One process per tenant.** Rejected for now: it is a deployment option, not a code boundary, and
  it does not remove the need for the tenant id in the store.
