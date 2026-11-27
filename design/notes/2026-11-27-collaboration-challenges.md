# Collaboration challenges

**Status:** design note, draft. Preserves the ten challenges from the retired tenancy draft,
reframed to workspaces. It is not a spec and changes no code.
**Date:** 2026-11-27
**Companions:** `design/decisions/0008-work-is-shared-in-one-workspace.md`,
`design/notes/2026-11-27-workspaces-practices-and-governed-work.md`

## What this note is

The tenancy draft asked what multi-tenancy changes. The answer is still useful, but the word was
wrong. This note keeps the analysis and replaces "tenant" with "workspace." The unit of isolation
is the workspace. The unit of experience is the person. Many people share one workspace.

This is not "add a column." It changes the store's schema, the hub's deployment, the resources'
ownership, the screens' split, and the billing. The rest of this note works the challenges and
names what changes.

## The challenges

### 1. The store

Current: one SQLite file per data folder, event-sourced.

Options:

- **A file per workspace.** The data root becomes a workspaces root. Strongest isolation, per
  workspace backup, restore, deletion. Cost: N files, a registry, more migrations.
- **A shared database with a workspace id.** One file, `workspace_id` on every row. Cheapest, but a
  missing `WHERE` is a leak. Cross-workspace queries possible, which is bad.
- **A shared database with row-level security.** One database, policies enforce the workspace.
  Strongest enforcement in a shared database. Cost: a server database and a migration.

Recommendation: the store port takes a workspace. The first adapter is one SQLite file per
workspace. A hosted adapter may use one database per workspace or row-level security. A file per
workspace keeps the current code closest and the isolation strongest.

### 2. The hub

Current: one hub = one store = one workspace.

Options:

- **A hub per workspace.** Isolation by process. Cost: orchestration.
- **A shared hub with a workspace id.** One hub serves many workspaces. Noisy neighbor risk.
- **A router with hubs behind it.** A hybrid.

Recommendation: a hub per workspace on a rented platform. The personal app is a hub of one. A
shared hub is a later scaling optimization.

### 3. The core

Every port takes a workspace. The core and the hub carry it from the request to the store. Wide but
mechanical. The plumbing changes; the behaviour does not.

### 4. The resources

Each resource is a connection with an owner. A connection belongs to a workspace or a person. A
team's mail is the workspace's; my mail is mine. A person can bring their own; the workspace can
share. The Banty connection belongs to the workspace when the team shares it, to the person when it
is theirs.

### 5. The cast and the agents

The cast is the workspace's enabled characters, with personal characters allowed. A character's
model, prompt, tools, permissions, budget, and session are scoped to the workspace. A character
cannot see another workspace's data. The session key is workspace + task/thread + character.

### 6. The policy and the ledger

Policy and ledger are scoped to the workspace. Every decision names the rule that made it. "Denied
by rule 7" stays. The workspace is the context. An organization layer may sit above the workspace
later, but it is not the first layer.

### 7. The screens

The personal experience stays personal: each person has their own cards and attention. The shared
views are the workspace's: the cast, the resources, the spend, the exceptions. The personal app is
a device; the team view may be a web view. The same core, two shells.

### 8. The deployment

Rent everything. A hub per workspace, a managed database per workspace or a shared one with
row-level security. The personal app is a hub of one. The enterprise answer is "the workspace lives
in your cloud account."

### 9. The billing

Billing is per workspace or per person. The workspace registry holds people and limits. A later
organization layer can group workspaces for billing. The first release does not build billing.

### 10. The data

Residency, deletion, and export are per workspace. A workspace may be a file or a network database;
portability is a property, not a format. The workspace's data stays in the workspace's store. Keys
never travel in an export.

## What changes

- The store's schema and queries gain a workspace id.
- The hub carries a workspace.
- The core's ports take a workspace.
- The resources, cast, policy, ledger, and sessions are scoped to the workspace.
- The screens split into personal and shared views.
- The deployment is a hub per workspace.

## What stays

- The outcome-states design.
- "Denied by rule 7, never model decided."
- Resources as the layer.
- The ledger.
- The personal experience.
- The many-agents idea.

## Open questions

1. Does the workspace registry hold billing and limits, or does a later organization layer? The
   first answer is the registry holds people and limits; billing is a later layer.
2. Can a person belong to many workspaces? Yes, at least. The product starts with prosumers sharing
   practices.
3. Does the task model need person attribution in the entry, or does the workspace stand in? The
   first answer is the workspace owns the entry; the person is the writer.
4. What is the session key? Workspace + task/thread + character.
5. What is the policy scope order? Workspace → task/character. An organization layer may sit above
   the workspace later.
6. What is the export format for a workspace? A manifest with a version, and keys never in it.

## What this note does not settle

- No schema, migration, or code change.
- No policy language or rule syntax.
- No billing or plan packaging.
- No implementation order beyond the store boundary and the core's ports.
