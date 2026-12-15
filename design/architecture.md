# Architecture

Status: seed, 2026-11-26. This is the arc42-lite view: only the sections that currently earn their
place.

## 1. Goals and constraints

Thread Flow is a dispatcher over resources. A person turns conversations and requirements into
tasks, the dispatcher assigns each task to a suitable resource, and a character does the work with
tools the person permits.

Current constraints:

- The first channel is email. The first release reads, drafts, and sends email.
- A character is a resource. Built-in characters ship as templates; a person may clone and edit
  one, or configure their own on the same runtime.
- A bring-your-own character uses our runtime. The person supplies the model provider; the loop,
  tools, permissions, session, cost record, and audit stay ours.
- OpenAI-compatible HTTP is the model adapter, not an agent protocol.
- An external agent that runs its own loop gets a separate assignment contract later.
- The existing task ledger, run loop, permissions, screens, hub, and shell stay.
- The system is local-first and keeps the person's records on their device.

## 2. Context and scope

Outside Thread Flow:

- the person, through the screens and the keyboard
- one or more email accounts, over IMAP and SMTP
- a model provider, usually an OpenAI-compatible endpoint
- the operating system's key store, file system, notifications, and clock
- later: group chat, Banty, calendars, external agents

Inside Thread Flow:

- the screens and shell
- the server, when the screens are in a browser
- the service and its dispatcher
- the task ledger
- the resource registry and assignments
- the practices and their routines
- channels and their adapters
- the agent runtime and its tools
- provider profiles
- persistence, sessions, audit records, and cost records

Not in 0.0.0: automatic email triage, Gmail and Outlook APIs, group chat, external agent processes,
and per-channel spend limits.

## 3. Building blocks

| part | job | current state |
|---|---|---|
| task ledger | tasks, commitments, moves, links, readiness, priority, usage, persistence | built |
| practices | a shareable way of working: roles, routines, policy, required resources, and templates | built |
| service and dispatcher | rules, views, runs, attention, scheduling | built; dispatch fills a card nobody owns through a strategy, never replaces a name, the dealer names the order, the legal move, and the wait, and a change of what wants the person reaches the wrapper once |
| resource registry | provider profiles, character specs, templates, roles, availability | built |
| character templates and cast | built-in templates, user clones, role assignments | built |
| assignment ledger | task-to-resource assignments, states, the one wait, reasons | built as a record derived from entries, with a blocked reason and a roster |
| channel port | normalized threads, messages, drafts, sends, watches | reading, thread-to-card, drafts, sends, and reply matching built; watches wait |
| email adapter | IMAP and SMTP; maildir for tests | IMAP and maildir reading built; maildir saves a reply and sends nothing; SMTP waits |
| agent runtime | run loop, tools, permissions, sessions, context, cost | built |
| provider profiles | model endpoint, key reference, models, quirks, preferences | built-ins and user profiles |
| settings screen | providers, characters, templates, roles, and mailboxes | built |
| knowledge base | a derived index over one or more folders, answering only pointers with revisions | planned |
| screens and shell | home, inbox, thread, cards, card, new card, roster, settings, status, help, rail | built |
| hub | HTTP and SSE for the screens | built |

The task ledger and run loop are the strongest existing foundations. The new work sits above and
beside them; it does not replace them.

The first refactor is configuration. Before the email path, Thread Flow loads the resource
registry, seeds one default character when it can, and lets the person add and test a provider,
clone a character, and assign roles. A run then uses that character's model, prompt, tools, and
permissions.

## 4. Runtime view

The first vertical path:

1. An email arrives. The adapter fetches it and normalizes it into a thread and its messages.
2. The person opens the thread and asks Thread Flow to make tasks from it.
3. The card maker proposes one or more tasks with a title, brief, needs, dependencies, and a
   suggested character.
4. The person edits and adds the tasks.
5. The dispatcher fills a card whose doer is nobody: it filters the cast by capability, then ranks
   the rest through the person's strategy and writes the reason (`DSP-strategy`). It never replaces
   a doer a card names.
6. An assignment is written: task, resource, role, thread, channel, budget, deadline, state, and
   the reason the resource was chosen.
7. The character runs with its tool kit and session. It may read the thread, use files, and draft a
   reply.
8. Sending is proposed by default. The person approves, and the adapter sends.
9. The assignment enters waiting-on-external. A reply, a deadline, or a person's decision changes
   it.
10. The task and its artifacts are recorded. The attention layer shows what needs the person next.

A task that needs no external reply ends when its result is accepted. A task that sends a message
does not end at send time.

## 5. Crosscutting concepts

**Configuration.** The resource registry is the source of truth for providers, characters,
templates, and roles. Built-ins are versioned templates; user records are resources. A change is
written to persistence first, then applied to the shared registry, so the next provider call sees
it without a restart.

**Ownership.** Every resource has a source: builtin, user, or external. A clone belongs to the
person. A built-in stays a versioned default.

**Permissions.** A run uses the permissions of its character. Reading and drafting may run alone.
Sending, spending, writing outside the working folder, and erasing are proposed or refused by default.
The permission check happens before the action, never after.

**Trust.** A BYO provider sees whatever the character sends it. A channel may carry a per-channel
policy about which providers may see its content, whether the content may leave the device, and
whether zero-data retention is required.

**Secrets.** A provider profile names a key reference, not the key. The first implementation may
read the environment; the target is the operating system's key store.

**Audit.** Every dispatch decision, send, approval, refusal, and external wait leaves a record. The
record names the task, resource, channel, provider, and time. It does not keep the message body
unless the person has chosen to keep it.

**Idempotency.** Inbound email, sends, task creation, and assignments each carry a stable external
id or request key. A retry must not duplicate a task, a message, or a run.

**Sessions.** A character owns its session. A cloned character starts with an empty session, not
the template's history.

**Cost.** A model request is recorded against the task and the character. A budget belongs to a
resource and an assignment, not only to the whole server.

**Time.** Waiting-on-external is a real state with a deadline and a next check. A restart must not
forget that a reply is outstanding.

## 6. Quality requirements

- No email is sent without an explicit approval unless the person granted that channel permission.
- No inbound reply is lost or attached to the wrong thread.
- A restart keeps tasks, threads, profiles, characters, roles, assignments, waits, and artifacts.
- A provider change applies to the next model call without a restart.
- A clone keeps the template version it came from.
- The whole email path is testable with maildir and recorded model replies.
- The dispatcher can explain every assignment in one line.
- The system works with no network except the mail and model endpoints the person configured.
- The first release requires a model. A workspace without one is in setup, and no character runs
  until a model answers (ADR 0017).

## 7. Risks and technical debt

- **OpenAI compatibility drifts.** Providers differ on tools, streaming, usage, JSON schema, and
  errors. Keep quirks in provider profiles and test against recordings.
- **IMAP is not one protocol in practice.** Gmail, Exchange, Dovecot, and others differ on folders,
  flags, threading headers, and rate limits. Build the adapter around a small contract and test
  the edges.
- **Email is hostile input.** Messages can carry prompt injection, HTML tricks, tracking pixels,
  and attachments. Treat body text as untrusted, sanitize HTML, and do not let a message grant a
  permission.
- **Keys are easy to leak.** Keep them out of logs, snapshots, sessions, and model context.
- **A live registry changes under a call.** A model call keeps the profile it started with; the
  next call reads the registry again. Do not let a profile edit split one run's identity.
- **A provider test is not a generation test.** `/models` proves reachability and a key; it does
  not prove that a model answers.
- **Template versions drift.** A clone pins a version; reapply is explicit, never silent.
- **Auto-triage will produce false positives.** Manual intake first; suggestions later; automatic
  actions only with rules.
- **Dispatch ranking is the person's.** Capability and availability are the floor; price, time, and
  social standing are the strategy's weights, and the choice names its reason (ADR 0012). Do not
  hide that choice in code.
- **External agents will pressure the model.** Keep their contract separate from chat completions
  so Thread Flow's permissions and audit do not disappear.
