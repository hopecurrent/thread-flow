# 0008. Tenancy is a boundary from the start

- Status: Accepted
- Date: 2026-11-27
- Affects: task store, core, program, hub
- Specs: `specs/01-tasks.md`, `specs/04-the-program.md`, `specs/06-resources.md`

## Context

The store keeps one person's work in one SQLite file. That is the right shape for a personal
dispatcher. It is the wrong shape for a team or an enterprise, where one deployment serves many
people and their data must not mix.

Retrofitting tenancy is a store rewrite. Every table, every query, every migration, and every
backup changes. The cheap moment to add the boundary is the first schema. The expensive moment is
after the first customer.

The person who runs Thread Flow does not plan to own servers. Deployment will be rented: a managed
database, a managed host. That makes a per-tenant database or a row-level tenant boundary both
viable, and it makes the boundary a deployment choice rather than a hardware one.

## Decision

The tenant boundary is explicit from the first schema, even though the first release runs one
tenant.

- Every stored record carries a tenant id: the task entries, the resources, the settings.
- The store port takes a tenant. No method reads or writes without one.
- The core and the hub carry the tenant from the request to the store. A request with no tenant
  is a single-user install, and it gets a fixed tenant id.
- The first adapter is one SQLite file per tenant. A hosted adapter may later use one database per
  tenant or row-level security in a shared database; the port does not change.
- The tenant registry is itself a resource. A tenant names its people, its cast, and its limits.

The first release does not build a tenant admin UI or billing. It builds the boundary so that
adding them later is a new adapter and a new screen, not a rewrite.

## Consequences

- Every query and migration carries a tenant id from the start. Slightly more code now.
- The single-user install stays simple: one tenant id, one file.
- An enterprise deployment can isolate by database, which is the strongest isolation short of
  separate hardware.
- Backup, restore, and deletion become per-tenant operations, which is what compliance will ask
  for.
- The boundary is not authentication. Identity stays a bolt-on: a tenant id is not a user id, and
  the first release does not verify who is asking.

## Alternatives considered

- **Add tenancy when the first enterprise customer arrives.** Rejected: the person running this
  said it must work from the start, and the rewrite is the expensive part.
- **One shared database with a tenant column and no enforcement.** Rejected: a missing `WHERE`
  is a data leak. The port takes the tenant so the query cannot forget it.
- **One process per tenant.** Rejected for now: it is a deployment option, not a code boundary,
  and it does not remove the need for the tenant id in the store.
