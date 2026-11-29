# The dealer seam

**Question.** How does the board become one answer to the person: what matters now, which move is
legal right now, and what is not the person's to do yet?

**Answer.** The dealer is a role beside the card maker, the doer, and the explainer. It reads the
ledger and writes nothing. `needs::by_priority` gives the order, `needs::need` says what the person
owes, `cards::actions` says which moves are legal, and `needs::shown` groups equals. The dealer
turns those into an `AdviceView`. A model may add one sentence beside the advice when the person
allows it; it cannot change a row.

The requirements are `DEAL-order`, `DEAL-rules`, `DEAL-moves`, `DEAL-waits`, `DEAL-ties`,
`DEAL-write`, `DEAL-one`, and `DEAL-speech` in [`specs/03-service.md`](../../specs/03-service.md).

## The two sides

| side | what it knows |
|---|---|
| `domain` | priority, need, the tie group, and the wait |
| `service` | the legal actions, the advice rows, and the one sentence's run |
| `protocol` | `Advise` down, `Advice` up, and the board's copy for the rail |
| `screens` | the rail's one line, and the board's list of the rest |

## The record

```text
AdviceRow { order, card, what, action: Option<Action>, rule, wait: Option<AdviceWait>, tie }
AdviceView { rows, sentence: Option<String> }
AdviceWait { on, what, until: Option<Time> }
```

`order` is the row's place in `by_priority`. `rule` is one `ATTN-*` id. `tie` is the half-open
group `needs::shown` gives that place. `sentence` is the only field a model supplies, and it is
absent when the host is down or the setting is off.

## Invariants

1. **The ledger orders.** A row's order is its `by_priority` place, and the rows follow it.
2. **Only legal moves.** A row's action is in `cards::actions` for the card and the person, or the
   row is dropped.
3. **No writes.** `Advise` is a view; it adds no entry, artifact, or assignment.
4. **A wait is named.** A row without a move says what it waits on, and when it has a deadline.
5. **A tie stays a tie.** Equals share the group `needs::shown` gives them.
6. **One wake, one sentence.** The advice is recomputed when attention changes; the model is
   called at most once per wake, and only when the person turns the sentence on.
7. **The dealer has no authority.** Its character has no tool that moves, merges, accepts, or
   publishes, and the advice type has no field that could carry a write.

## Failure classes and their oracle

| failure | the oracle |
|---|---|
| a row out of the ledger's order | the dealer test that compares every row's order with `by_priority` |
| a move the card does not allow | `a_hand_written_advice_with_an_illegal_move_is_dropped` |
| a model's sentence changing a row | `with_the_host_up_one_call_adds_one_sentence_and_changes_no_row` |
| an advice that writes | `the_dealer_writes_nothing_to_the_store` |
| an empty board when the host is down | `with_the_host_down_the_advice_is_complete_and_no_model_is_called` |

## Non-goals

- **The dealer's own run kind.** The sentence uses the explain shape on the top card, not a new
  subject for `CORE-runs`.
- **A chat surface.** `Say` belongs to the card maker.
- **Advice about cards that need nothing.** Such a card may be left out entirely.
- **A standing session key.** The dealer keeps no conversation across wakes.
