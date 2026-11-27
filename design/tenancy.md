# Tenancy: the design and the challenges

**Status:** draft. A design task in its own right, not a flag. It may rewrite the store and the
hub.
**Date:** 2026-11-27
**Companions:** `design/outcomes.md`, `design/decisions/0008-tenancy-is-a-design-task-from-the-start.md`,
`roadmap/0.0.0-first-slice.md`

## The short version

The unit of isolation is the tenant. The unit of experience is the person. A tenant is a team or an
organization; a person is a member with their own dispatcher. The tenant shares resources, policy,
cast, and budget. The person keeps their own tasks, their own screen, and their own attention.

This is not "add a column." It changes the store's shape, the core's ports, the hub's deployment,
the resources' ownership, the screens' split, and the billing. It may rewrite the store and the
hub. The rest of this doc works the challenges and names what gets rewritten.

## The tension

The product is a personal dispatcher. Multi-tenancy is a team and enterprise requirement. The
resolution is not to make the product less personal. It is to make the tenant the shared shell and
the person the unit inside it. A team does not get one dispatcher; it gets many dispatchers, one
tenant. The team's admin sees the tenant; the person sees their own cards.

## The challenges

### 1. The store

Current: one SQLite file per data folder, event-sourced. The tenant is implicit in the file.

Options:

- **A file per tenant.** The data folder becomes a tenants root; each tenant gets its own SQLite
  file. Strongest isolation, per-tenant backup, restore, deletion, and migration. Cost: N files, a
  registry, N migrations.
- **A shared database with a tenant column.** One file, `tenant_id` on every row. Cheapest, but a
  missing `WHERE` is a leak. Migrations once. Cross-tenant queries possible, which is bad.
- **A shared Postgres with row-level security.** One database, policies enforce the tenant. The
  connection sets the tenant. Strongest enforcement in a shared database. Cost: Postgres, RLS
  policies, a migration from SQLite.

Recommendation: the store port takes a tenant; the first adapter is one SQLite file per tenant; the
hosted adapter is Postgres with RLS or schema-per-tenant. The port is the rewrite point; the
adapters are the work. A file per tenant keeps the current code closest and the isolation strongest.

What rewrites: the schema (tenant on every entry), the queries (tenant on every call), the
migrations (tenant per file), the backups (tenant per file), the registry (new).

### 2. The hub

Current: one hub = one core = one data folder.

Options:

- **A hub per tenant.** One process per tenant. Isolation by process. Cost: N processes, N ports,
  orchestration. The "no servers" answer is "one container per tenant" on a rented platform.
- **A shared hub with tenant routing.** One hub serves many tenants; the request carries the
  tenant; the hub resolves it to a core. Cost: the core must be per-tenant inside the hub, or the
  core must be stateless and the store per-tenant. Noisy neighbor risk.
- **A router in front, a hub per tenant behind it.** A hybrid.

Recommendation: a hub per tenant, on a rented platform. The personal app on the device is a hub of
one. The team's hub is a hub of one tenant. The shared hub is a later scaling optimization.

What rewrites: the hub's start (a tenant, not a data folder), the hub's door (a tenant in the
request), the hub's logs (a tenant on every line). The program's `live` and `app` commands gain a
tenant.

### 3. The core

The core is "a library each app links." Multi-tenant means every port takes a tenant. The core's
context carries the tenant. The core's `run` carries the tenant. The core's `view` carries the
tenant. The core's "who" becomes "the person in the tenant."

What rewrites: the ports (tenant on every call), the context (tenant in the struct), the tests
(tenant in every fixture). Wide but mechanical. The core's logic does not change; its plumbing does.

### 4. The resources

Each resource is a connection with auth. The design needs to say whose connection it is.

Recommendation: a connection belongs to a tenant or to a person, and the record says which. A
team's mail is the tenant's; my mail is mine. A person can bring their own; the tenant can share.
The resource layer carries "whose" and "what it may do."

The Banty hub: a team's Banty is the team's. One Banty per tenant. The personal app's Banty is the
person's.

What rewrites: the resource records (owner, tenant), the auth (per tenant), the "what it may do"
(per tenant policy).

### 5. The agents and the cast

Each character runs in a tenant's context. The cast is per tenant or per person. The model table is
per tenant. The spend is per tenant. The character's memory is per tenant.

Recommendation: the cast belongs to the tenant; a character can be shared or personal. The model
table belongs to the tenant. The spend belongs to the tenant. The memory belongs to the tenant. The
"many agents" run in the tenant's context and cannot see another tenant's.

What rewrites: the cast's storage (tenant), the model table (tenant), the spend (tenant), the
memory (tenant).

### 6. The policy and the ledger

Policy per tenant. The ledger per tenant. The decision record per tenant. The "denied by rule 7"
record is per tenant. The admin views are per tenant. The "who" in the policy is the tenant's
people.

What rewrites: the policy's storage (tenant), the ledger (tenant), the decision record (tenant).
The "denied by rule 7" language does not change; the tenant is the context.

### 7. The screens

The personal screens are one person's. The team screens add: the team's cast, the team's resources,
the team's policy, the team's spend, the team's admin. The admin surface is the team's. The Tauri
app is one person's device; the team admin might be a web view.

Recommendation: the personal screens stay on the device; the team screens are a web view. The same
core, two shells. The admin surface is the team's, and it is the governance primitive the user
wants day one.

What rewrites: the shell's tenant (a person's device is a tenant of one), the team's web views
(new), the admin's dashboards (new).

### 8. The deployment

Rent everything: a managed Postgres per tenant or a shared Postgres with RLS; a container per tenant
or a shared hub; a CDN for the screens; a queue for the runs. The "no servers" answer is "we rent
the platform, the tenant gets a slice."

What rewrites: the deployment's shape (per tenant), the backups (per tenant), the monitoring (per
tenant), the billing (per tenant).

### 9. The billing and spend

Spend per tenant. The model table per tenant. The budget per tenant. The "many agents" spend is the
tenant's. The "spend" screen is the tenant's.

What rewrites: the spend's storage (tenant), the budget (tenant), the billing (new).

### 10. The data

Residency per tenant. Deletion per tenant. Export per tenant. The "data stays in your cloud" answer:
the tenant's store lives in the tenant's cloud account. That is a deployment option, and it is the
enterprise answer.

What rewrites: the export (tenant), the deletion (tenant), the residency (tenant).

## What this rewrites

- The store's schema, queries, migrations, and backups.
- The core's ports, context, and tests.
- The hub's start, door, and logs.
- The protocol's request (a tenant).
- The resources' ownership.
- The cast's, model table's, spend's, and memory's storage.
- The policy's and ledger's storage.
- The screens' split (personal device, team web).
- The deployment's shape (per tenant).
- The billing (new).

## What stays

- The outcome-states design.
- The policy "denied by rule 7, never model decided."
- The resources as the layer.
- The ledger.
- The personal experience.
- The "many agents" idea.

## Open questions

1. Is the tenant the team, or the organization? A team inside an org is a sub-tenant. The first
   answer is "the tenant is the org; the team is a person's group." But "a group is what forms
   between people" suggests the group is not a record. Which is the tenant?
2. Does a person belong to one tenant or many? A contractor works for several. The first answer is
   "one tenant per person," but the enterprise may want many.
3. Is the personal app a tenant of one? The first answer is yes, and the person's tenant id is
   fixed. The device's store is a tenant.
4. Who owns the model table, the tenant or the person? The first answer is the tenant, but a person
   may bring their own key.
5. Does the Banty hub belong to the tenant or the person? The first answer is the tenant.
6. What is the migration story from a single-tenant store to a multi-tenant one? The first answer is
   "a single-tenant store becomes a tenant of one; the registry records it."

## What the first slice should do

1. Add the tenant to the store's port and schema. One SQLite file per tenant. The registry.
2. Thread the tenant through the core's ports and context.
3. Make the hub take a tenant. The personal app is a tenant of one.
4. Add the tenant to the protocol's request.
5. Add the tenant to the resources, the cast, the model table, the spend, the policy, the ledger.
6. Split the screens: personal device, team web.
7. Add the admin surface.
8. Add the deployment: one container per tenant, a managed Postgres per tenant.
9. Add the billing.
10. Add the migration: a single-tenant store becomes a tenant of one.

## Why this is a design task, not a flag

The flag is "add a tenant id." The design task is "the store's shape, the hub's deployment, the
resources' ownership, the screens' split, and the billing all change." The flag is a day; the
design task is a rewrite. The user asked to solve the challenges now, so this doc works them and
names the rewrite.
