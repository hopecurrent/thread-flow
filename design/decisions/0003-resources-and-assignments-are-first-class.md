# 0003. Resources and assignments are first-class

- Status: Accepted
- Date: 2026-11-26
- Affects: core, store, screens, program
- Specs: `specs/01-tasks.md` if task fields change; `specs/03-the-core.md` for dispatch; new resource and assignment specification

## Context

The dispatcher today orders ready tasks and starts a character on each. The task records its doer,
but there is no durable record of why a resource was chosen, what it was allowed to use, how long
it had, or what it produced.

That is enough for a task board with one character. It is not enough for a dispatcher over many
resources, external waits, retries, reassignment, or budgets.

## Decision

Add three records above the task ledger:

**Resource** — anything dispatchable or usable:

- person
- character
- channel account
- folder (a working folder, repository, or document set; renamed from *workspace* in ADR 0008)
- budget

**Assignment** — the dispatcher's unit of work. It links a task to a resource and carries:

- role: doer, card maker, explainer, moderator, watcher, or a later role
- channel and thread, when the work reaches the outside world
- budget, deadline, and lease
- state: queued, assigned, running, waiting-on-person, waiting-on-external, blocked, done, failed,
  canceled
- the reason the dispatcher chose this resource
- the artifacts it produced

**Artifact** — a durable result: file, commit, draft, sent message, summary, or decision.

The task ledger remains the source of truth for the work and its commitment. The assignment ledger
is the source of truth for who is doing it, under what limits, and what came back.

The dispatcher filters by capability, channel permission, availability, budget, and trust, then
ranks by the person's preference and cost. It writes its reason with every assignment.

## Consequences

- The task's doer field stays for compatibility, but an assignment is what the dispatcher reads and
  writes.
- The store gains resources, assignments, and artifacts, with a migration.
- Runs point at an assignment, not only a card.
- Retry, reassign, escalate, and cancel become assignment operations.
- Attention can say what answering an ask unblocks.
- The screens get a roster and an assignment view.
- Dispatch ranking becomes an explicit policy, not a hidden comparison in code.

## Alternatives considered

- Keep only `task.doer`. Rejected: no reason, no limits, no history, no external wait.
- Put assignments in the task's session. Rejected: sessions belong to characters, and a
  reassignment must not require reading a model's history.
- One global queue outside the store. Rejected: it dies on restart and cannot explain itself.
- Let an external orchestrator own dispatch. Rejected: Thread Flow would stop being the dispatcher.
