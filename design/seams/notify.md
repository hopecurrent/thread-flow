# The notification seam

**Question.** How does the core tell the wrapper that the person can act now, without writing a
log or choosing a device?

**Answer.** The core derives the attention set from the ledger. When it changes, the core sends
the wrapper a `Notice { card, rule, at }` for each entry that entered, and one `Free { card }` when
a card's entry leaves. The wrapper fills the `Notify` port: a desktop notification, a line in its
own log, or a recording in a test.

The requirements are `ATTN-*` and `NOTIFY-*` in
[`specs/03-service.md`](../../specs/03-service.md).

## The two sides

| side | what it knows |
|---|---|
| `domain` | the state, the assignment, and the one wait |
| `service` | the attention rules, the transition, and the dedupe identity |
| `ports` | `Notice`, `Free`, and `Notify` |
| `protocol` | the rule on each attention row, and the `Status` view's own-work section |
| `server` | the hub's log adapter |
| `shell` | the device adapter, grouped by card |
| `testkit` | the recording adapter |

## The record

```text
Notice { card, rule, at }
Free   { card }
```

`rule` is one `ATTN-*` id. `at` is the version of the entry that put the entry in the set. The
identity is `(card, rule, at)`. No notice carries a card body, a model's words, or a key.

## Invariants

1. **No notice for work.** A wait on work that still has a next check is silent.
2. **One arrival, one leaving.** The person's turn arrives with one notice and leaves with one
   free.
3. **A restart is silent.** A set already true when the core starts is its baseline.
4. **The rule is in the spec.** Every notice names an `ATTN-*` id a reader can find.
5. **The wrapper decides how.** The core never writes a log or reaches a device.

## Failure classes and their oracle

| failure | the oracle |
|---|---|
| a notice for a build still polling | the service test that ticks a work wait and sees no notice |
| a notice on a restart | the service test that reopens the store and sees no notice |
| a repeated notice for one version | the fake's recording and the dedupe identity |
| a notice carrying card text | the notice's shape, and the test that formats it |
| a blocked card missing from the person's list | the service test for `ATTN-blocked` and its unmet need |

## Non-goals

- A mobile push channel, email notifications, or a preference screen.
- A second durable record of attention. The entries are the record.
- Changing the rules `needs.rs` already has. The attention module adds rules beside them.
