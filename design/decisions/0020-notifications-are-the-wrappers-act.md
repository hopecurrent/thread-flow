# 0020. A notification is the wrapper's act, on a transition

- Status: Accepted
- Date: 2026-11-30
- Affects: ports, service, protocol, server, shell, testkit
- Specs: `specs/03-service.md`; `specs/06-resources.md`

## Context

The person supervises states, not work. The core already derives what wants the person from the
ledger, and the dealer already orders it. What was missing is the edge: when the set changes, the
person is told once, and when it leaves, work may go on.

`CORE-nowrite` says the core writes no log. A notification is not a log: it is an act on the
wrapper's device. The core may say what changed and which rule says so; only the wrapper knows
whether the device has a notification centre, a log, or a test recorder.

## Decision

The core derives the attention set as a pure function of the graph, the assignment ledger, the
clock, and the repository's patience. Each entry names its `ATTN-*` rule and the version of the
entry that put it there.

On a change of that set, the core calls a `Notify` port with a `Notice { card, rule, at }` for each
entry that entered, and one `Free { card }` for a card whose entry left. The notice carries no card
body, model text, or key. The identity of a notice is `(card, rule, the entry's version)`, so a
restart re-derives the set silently, and a card that flaps within one version does not make a
stream.

The adapters differ by wrapper: the shell shows an operating-system notification grouped by card;
the hub writes one fixed event to its own log; the testkit records. The core depends on none of
them.

## Consequences

- The core gains a port and a small in-memory baseline; the entries stay the only durable record.
- The protocol gains the rule on every attention row and the `Status` view's own-work section.
- A folder gains a patience, so a wait that no one can end comes back to the person.
- The dealer's rows use the same rule ids, so its advice and the notice name the same reason.
- A wrapper that starts over an existing store emits nothing for what was already true.

## Alternatives considered

- **Notify on a timer.** Rejected: it is a stream of states the person already saw, and it says
  nothing about the transition that made work possible.
- **Put the notification text in the core.** Rejected: `CORE-nowrite`, and a model's or a card's
  words are not the core's to put on a device.
- **Persist the attention set.** Rejected: it is derived, and a second table could disagree with
  the entries. The in-memory baseline plus the version is enough.
- **One rule for every wait.** Rejected: a build still being polled is silent, a wait that woke
  into the person's attention is `ATTN-wait-ended`, and a wait with no next check is
  `ATTN-wait-expired`.
