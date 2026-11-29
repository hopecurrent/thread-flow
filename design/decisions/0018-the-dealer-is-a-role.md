# 0018. The dealer is a role, and the ledger decides what it says

- Status: Accepted
- Date: 2026-11-29
- Affects: domain, service, protocol, screens
- Specs: `specs/03-service.md`; `specs/06-resources.md`
- Supersedes: 0007 in part (the cast has four roles, not three)

## Context

0007 wired three roles: card maker, doer, and explainer. A person also needs one character that is
always there and reads the whole board: what matters now, which move is legal now, and what is not
the person's to do yet. That is not the card maker, which shapes one card by conversation, not the
explainer, which answers a question about one card, and not the dispatcher, which fills a doer.

The order and the legal move already exist as pure functions. `needs::by_priority` orders the
ready cards, `needs::need` says what the person owes, `cards::actions` says which moves the person
may make, and `needs::shown` groups equals. Paying a model to restate them would be waste, and a
dealer whose advice depended on a model would leave the board empty when the model host failed.

## Decision

`Role::Dealer` is the fourth role. Its character has no tool that writes, moves, publishes, or
merges. The dealer writes nothing: `Advise` is an intent and `Advice` is a view, and the advice
type has no field that could carry an entry, artifact, or assignment.

The advice follows the ledger:

- each row's order is its place in `by_priority`;
- each row names the rule that put it there, an `ATTN-*` id;
- its move is zero or one `Action` from `cards::actions`, and an action outside that set is
  dropped;
- a row with no move says what it waits on and, when there is one, its deadline;
- equal cards share the group `needs::shown` gives them.

The advice is recomputed when the attention set changes and served from memory between those
changes. A setting that is off by default may let the dealer put the advice into one sentence from
one Explain-shaped call on the top card. The sentence sits beside the advice; it never changes an
order, a move, or a rule. With the host down, only the sentence is absent.

## Consequences

- The cast has four roles, and the first seeded character fills all four.
- The protocol gains `Advise` and `Advice`, and the list carries the advice for the board and the
  rail.
- `specs/03-service.md` gains the `DEAL-*` requirements; `CAST-roles` names four roles.
- The dealer has no run kind of its own: the sentence uses the explain shape on the top card.
- Cards that need nothing may be left out of the advice; they are never given a move.

## Alternatives considered

- **A model decides the order.** Rejected: the ledger already orders, and a model's answer must
  not reorder, filter, or add.
- **The dealer is a doer on a standing card.** Rejected: the dealer reads every card, and a card
  is one task. `CORE-runs` would gain a subject that is not a card.
- **The dealer speaks through the card maker's chat.** Rejected: `Say` shapes one card; the dealer
  answers about the whole board.
- **No fourth role, reuse the explainer.** Rejected: an explainer answers about one card and has
  no part in the order; the dealer's job is the board and the legal move.
