# 0001. Threads are first-class

- Status: Accepted
- Date: 2026-11-26
- Affects: core, store, channels, screens
- Specs: a new specification for threads and channels; `specs/03-the-core.md` for the door; `specs/04-the-program.md` for the data folder

## Context

The existing code has card sessions, but no conversation that stands on its own. Email, group chat,
and pasted requirements all arrive as conversations before they become tasks. A thread also has to
carry a reply that answers a waiting task, and it has to survive a restart.

If email is treated only as a task source, Thread Flow loses the conversation after task creation.
If it is treated only as a card session, Thread Flow cannot represent a thread that has no task
yet, or one thread that produces several tasks.

## Decision

Add a first-class thread model, independent of channel:

- a thread has a channel, an external id, participants, subject, state, and linked tasks
- a thread holds messages, each with direction, sender, recipients, body, attachments, time, and
  external ids for reply matching
- a thread can exist with no task
- a thread can produce zero or more tasks
- a thread can answer, resume, or close a task
- a thread can wait on an external reply
- a thread and its messages are stored durably and survive a restart

Channel adapters normalize into this model. Email is the first adapter. Group chat and pasted
conversations use the same model later.

## Consequences

- The core needs thread and message records, not only card sessions.
- The store needs a new shape and a migration.
- The card maker can read a thread as its source material, not only the person's typed words.
- The screens need an inbox or thread view.
- Deduplication, reply matching, and sync cursors become part of the channel contract.
- A thread carries sensitive content, so the model and privacy policy must be explicit.

## Alternatives considered

- Treat each email as a task. Rejected: a thread may need several tasks, and a reply may arrive
  before any task exists.
- Reuse the card session as the thread. Rejected: a card session belongs to one card; a thread can
  outlive or precede every card.
- Keep threads only in the email adapter. Rejected: the dispatcher, intake, and attention layer
  need the same conversation model for every channel.
