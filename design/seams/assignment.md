# The assignment seam

**Question.** How does the dispatcher record which doer owns a card, and how does one card stand as
not running while it waits on a build, a person, or the world, without a second wait for each
practice?

**Answer.** An assignment is a record derived from the entries, one per card's current claim. It
names the card, its doer, its role, its state, the rule that chose it, and, while the card waits,
one `Wait`. The wait names exactly one of three things: work with a run to poll, a person to hear
from, or the world with a deadline. Email's waiting-on-external is that wait named for the
message's recipients, and a forge routine's build, review, or merge is the same wait. There is no
assignment table and no second wait in the service: a restart replays the entries and gets the same
assignment and the same wait back.

The requirements are `ASG-one`, `ASG-wait`, `ASG-wake`, `ASG-claim`, `ASG-wait-done`, and
`ASG-derived` in [`specs/03-service.md`](../../specs/03-service.md). Email's use of the wait is
`MAIL-wait` in [`specs/07-channels.md`](../../specs/07-channels.md).

## The two sides

| side | what it knows |
|---|---|
| `domain` | `Assignment`, `Wait`, `WaitOn`, `Claim`, the state machine, and the refusals |
| `ports` | nothing new: the entries go through `Store::append` and `Store::entries` |
| `persistence` | the seven new entry kinds in the entries table, with no new table or column |
| `service` | writing an assignment before a send, entering, waking, and ending it, and reading the wait for the views |
| `protocol` | the status row's wait, and the attention kind for a wait the person should hear about |

## The record

```text
Assignment { card, doer, role, state, since, rule, wait }
Wait       { on: WaitOn, since, deadline: Option<Time>, next_check: Option<Duration> }
WaitOn     = Work { run } | Person { who } | World { what }
```

`state` is one of `offered`, `claimed`, `running`, `waiting`, `finished`, `failed`, `released`.
`since` is the time of the entry that put the assignment in its state. `rule` is the readable rule
that chose the doer, because a decision that names no rule cannot be audited
([`design/outcomes.md`](../outcomes.md)).

The three `WaitOn` cases are the whole of it. A build, a CI run, and a script are `Work`; a
reviewer, the owner, and a correspondent are `Person`; a condition with no id to poll is `World`,
and it carries a deadline. Code is not a fourth case: a run to poll is work, and a person is a
person.

## Invariants

1. **`ASG-one`.** One card has at most one live assignment, where live is `claimed`, `running`, or
   `waiting`. The ledger keeps one `Assignment` per card, so a second offer to a live card is
   refused rather than kept beside the first.
2. **`ASG-wait`.** A wait enters only from `running`, names a `WaitOn`, and has a deadline or a
   next check. The name is 1 to 200 bytes with no control character, and a next check is longer
   than zero. A `World` wait has a deadline and no next check, because there is no id to poll.
3. **`ASG-wake`.** Waking is the only way out of `waiting`, to `running`, `finished`, or `failed`.
   `Finish`, `Fail`, and `Release` refuse a waiting assignment.
4. **`ASG-claim`.** A claim goes `offered` to `claimed`, or `claimed` to `running`, and nowhere
   else. A second claim on a card that runs or waits is refused. A claimed card whose process
   stopped takes a fresh claim to `running`, with the same doer, so recovery makes no second
   owner.
5. **`ASG-derived`.** The entries, and nothing else, are the record. Replay stops at the first
   assignment entry that breaks an invariant, and the store is then broken.
6. **`ASG-wait-done`.** A run that ends while the card waits does not report it done. The card
   stays as it stood, and the views say it waits.

## Illegal states and the mechanism

| the illegal state | the mechanism that keeps it out |
|---|---|
| a card with two live assignments | the ledger keeps one assignment per card; a second `Assign` is `AlreadyLive` |
| a wait with no `WaitOn` | `Wait::new` takes a `WaitOn`, its fields are private, and `WaitOn` has no empty name |
| a wait with no deadline and no next check | `Wait::new` refuses `NoBound`; `Change::Wait` carries no way around it |
| a wait from `offered` or `claimed` | the ledger refuses with `NotRunning` |
| leaving `waiting` without a waking | `Finish`, `Fail`, and `Release` refuse with `Waiting` |
| a second owner | `Claim` is not `Copy`, only `AssignmentLedger::claim` makes one, and the ledger refuses a claim from `running` or `waiting` |
| an assignment for a card the entries have not added | replay checks the card against the adds before the entry |

`Claim` is the ledger's permission value. Its fields are private, it is not `Copy`, and the only
way to write `Change::Claim` with one is `Change::claim`, which consumes it. A caller cannot hold
one and hand out copies.

## Failure classes and their oracle

| failure | the oracle |
|---|---|
| a store whose assignment entries break an invariant | `AssignmentLedger::replay` gives the entry's place and reason; `cards::load` turns it into `BrokenStore` |
| a second claim or an offer to a live card | the named domain tests (`a_second_claim_on_a_running_card_is_refused`, `an_assign_to_a_live_card_is_refused`) and the generated sequence property |
| a wait that says nothing or has no bound | `a_wait_with_no_bound_is_refused`, `a_wait_with_an_empty_name_is_refused`, and the generated sequence property |
| a wait that survives a restart | `a_wait_survives_a_restart_of_the_memory_store`, `a_wait_survives_a_restart_of_the_sqlite_store`, and the same suite through both stores |
| a run that ends on a wait reporting the card done | the mail test `a_card_from_a_thread_sends_a_reply_and_waits_for_its_answer` |
| the status view losing the wait | the status row carries `WaitView`; a wait the person should hear about is an `AttentionKind::Wait` row |

## Non-goals

- **Dispatch strategy.** Who should get an offered card, and how the dispatcher ranks doers, is
  `design/decisions/0012` and the roster item. This seam records the choice once something makes
  it.
- **A roster or an assignment view.** The status row shows the wait; a screen of who owns what is
  the next item.
- **Artifacts.** A commit, a draft, and a decision are separate records.
- **The forge port, branches, merge, and notification.** A practice wait names a run or a person
  through this seam; the calls that produce them are another seam.
- **`Doer::Nobody`'s blocked state.** A card with no doer is a task fact, and the notification that
  asks the person to pick one is `wait-notify`'s.

## Checks

- `cargo test -p thread-flow-domain --test assignment` names every transition and every refusal,
  and runs the generated entry-sequence property.
- The same file runs the wait-side suite against `MemoryStore` and `SqliteStore`.
- `cargo test -p thread-flow-persistence` keeps each new entry kind through both stores, because
  the store contract's sample holds one of each.
- `cargo test -p thread-flow-service --test mail` keeps `MAIL-wait` and `ASG-wait-done` with no
  second mechanism in `crates/`.
- `cargo xtask check --fast` is the whole gate.
