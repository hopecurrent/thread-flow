# Workspaces, practices, and governed work

**Status:** design note, draft. Proposes a model and records the seams another session must resolve.
It is not a spec and changes no code.
**Date:** 2026-11-27
**Companions:** `design/outcomes.md`,
`design/decisions/0008-work-is-shared-in-one-workspace.md`,
`design/notes/2026-11-27-collaboration-challenges.md`

## What this note is

This is the artifact from a conversation about what the product is after the first slice. It
keeps the model that survived the conversation, records where that model refines the workspace
decision (ADR 0008), and names the questions the next session must settle.

The short version:

- A **workspace** is the container of a body of work. It is portable by property, not by storage
  format: it can be a file, a folder, or a networked database.
- A **practice** is the shareable unit: a way of working with a goal, roles, routines, policy,
  required resources, and character templates.
- A **routine** is a reusable sequence inside a practice.
- A **character** is a shareable resource, with multiple sessions scoped to the work it does.
- **Policy** is layered and inherited. Every decision names its rule.
- The current **core** should be split, and its scheduling/assignment part renamed the
  **dispatcher**.

## The base model

| noun | what it is | owned or scoped by |
|---|---|---|
| user | a person's identity | the person |
| workspace | the container of tasks, resources, sessions, routines, policy, and artifacts | a user, or a team |
| practice | a shareable way of working: goal, roles, routines, policy, resource requirements, cast templates | the user or team that authored it |
| routine | a reusable sequence inside a practice | the practice |
| character | a named resource that acts: model, prompt, capabilities, tools, permissions, budget | a user, a team, or a workspace |
| resource | a character, mailbox, provider profile, workspace folder, or budget | the same as the containing workspace |
| task | one commitment: requester, doer, terms, state, links | the workspace |
| assignment | a durable task-to-character link, with role, state, lease, budget, and reason | the workspace |
| session | a character's state for one piece of work | workspace + task/thread + character |
| policy | a rule, with scope, effect, and reason | org, workspace, task, or character |
| entry | one append-only change | the workspace |
| artifact | a durable result: file, message, draft, commit, summary, decision | the task and its assignment |

The flexible part is the graph and the resource set. The fixed part is the commitment states and
the append-only entry log. That is why the model can carry many kinds of work without becoming a
new schema for each one.

## Workspace: portable and networked

Portability is a property of the workspace, not a requirement that it be a file.

A workspace can be:

- a folder or archive on the user's device, with a manifest, store, resources, routines, sessions,
  policy, and artifacts
- a networked database the user or their team hosts
- a corporate workspace held by the organization, in the organization's own cloud account

The same workspace format should be able to move between those. Export and import are first-class:
open a workspace from a file, switch between workspaces, take your data with you. Characters,
routines, and practices should also export and import as standalone bundles, so a person can share
one without sharing everything.

Keys and secrets never travel in an export. A character or practice bundle names key references,
not keys.

The product should not host a person's workspace by default. A corporate workspace is the
organization's, and an organization may host it. The person's workspace is theirs.

## Practice and routine as shareable units

A practice is the thing prosumers share. It is not a workspace, and it is not a task. It is the
way of working: "how we onboard a vendor," "how we run an incident," "how we release."

A practice can be:

- imported into an existing workspace, adding roles, routines, policy, and character templates
- instantiated as a new corporate workspace, with the organization's resources and people
- forked and edited, like a template

A routine is the repeatable part inside a practice: the sequence of outcomes, approvals,
escalations, and handoffs. A routine is not a hard-coded workflow graph. It is a set of outcomes
and states the dispatcher can follow, with policy deciding what may happen at each step.

## Governed execution of recurring work

The enterprise value is not "AI agents." It is governed execution of recurring work, with
visibility for the people who need a dashboard.

What an enterprise gets:

- **Continuity.** The escalation path, approval chain, and handoff survive the employee who used
  to remember them.
- **Consistency.** The same rule applies to every task, not to whoever is on shift.
- **Auditability.** Every action has an actor, a rule, a decision, and a time.
- **Escalation.** Exceptions route to the right person instead of disappearing into a phone call.
- **Resource governance.** Who may use which mailbox, repository, model, or budget.
- **Visibility.** The dashboard shows the state of the work, the waits, the exceptions, and the
  spend without asking a person to narrate it.

The "evil CEO wishes" joke points at something real: policy makes power explicit. It does not make
the wishes good. The product's claim should be legibility and contestability — everyone can see
the rule and the exception — not moral neutrality.

Shared and inherited policy is the right shape. An organization holds an org-level bundle; a
corporate workspace inherits it and may add narrower rules; a task or character may add an
exception. Personal workspaces are not governed by the organization unless the person brings the
work into a corporate workspace.

Every decision should name the rule that made it. The model proposes; the policy decides; the
ledger records which rule fired. The three-valued permission already in the code — alone, propose,
never — is the smallest expression of this.

A policy simulator is a tool for policy authors, not the product's headline. It answers "what
would this rule do for this request?" before the rule is enabled. Useful, but optional.

## The core split

The name "core" hides three different things. Split it:

- **ledger** — entries, tasks, commitments, graph, store. The current `crates/tasks`.
- **dispatcher** — scheduling, resource choice, assignments, attention, escalation.
- **runtime** — the model loop, tools, grants, sessions.
- **resources** — characters, mailboxes, providers, budgets, cast.
- **policy** — evaluation, rule language, decisions, audit records.
- **channels** — email, chat, connectors.
- **hub / program** — composition root.
- **screens / shell** — UI.

This is a naming and boundary change, not a behavioural one. The sentence to reason with becomes:
the workspace owns the dispatcher instance; the dispatcher owns assignments; the runtime executes
one assignment at a time; the policy decides what the assignment may do.

## How this refines the workspace decision

The workspace decision (ADR 0008) says the workspace is the container of a body of work, many
people share one workspace, isolation is between workspaces, and the store boundary is the
workspace. This note keeps that direction and adds the practice and routine layer.

Agreements:

- Isolation is a boundary, not a flag.
- The workspace is the collaboration and container boundary.
- Policy and ledger are scoped to the workspace.
- The personal experience stays personal.
- Deployment can be rented.
- The store port is the rewrite point.

Refinements:

- A workspace may be a file or a network database; portability is a property, not a format.
- A practice is the shareable unit between people and workspaces.
- A routine is the reusable sequence inside a practice.
- Characters, routines, and practices are exportable units.
- The core is split into ledger, dispatcher, runtime, resources, policy, channels, hub, and shell.

The seam to resolve first: **is a practice instantiated as a workspace, or imported into one?**

If a practice instantiates as a workspace, the practice is the template and the workspace is the
instance. If a practice is imported into an existing workspace, the workspace is the container and
the practice is a set of assets. The first is cleaner for a corporate workspace; the second is
closer to how a person shares a way of working. This note does not pick one.

## Questions for the next session

1. Does a practice instantiate as a workspace, or import into one? Write the answer as an ADR.
2. Can a person belong to many workspaces? The product starts with prosumers sharing practices,
   so the first answer is many workspaces, at least.
3. Does the task model need person attribution in the entry, or does the workspace's owner stand in
   for the person? This note does not propose a `Writer` → `Actor` rename. The current
   `Person`/`Character` shape is left alone.
4. What is the session key? This note proposes workspace + task/thread + character, and treats the
   current global `character-NAME` session file as too coarse.
5. What is the policy scope order? This note proposes workspace → task/character, with explicit
   deny winning and every decision naming its rule. An organization layer may sit above the
   workspace later.
6. What is the export format for a workspace, a practice, a routine, and a character? The manifest
   should carry a version, and keys should never be in it.
7. How does a corporate workspace relate to a personal workspace? Import, copy, or a live link?
   The first answer is import/copy, not a live link, so the person's data never becomes the
   company's by accident.
8. Does the workspace registry hold billing and limits, or does a later organization layer? The
   first answer is the registry holds people and limits; billing is a later layer.

## What this note does not settle

- No schema, migration, or code change.
- No decision on whether a practice instantiates as a workspace or imports into one.
- No policy language or rule syntax.
- No billing or plan packaging.
- No implementation order beyond the core split.
