# 0031. A card is a task, and a weave is a gate it goes through

- Status: Accepted
- Date: 2026-12-21
- Affects: the domain (what a card is), the service (the choice of a weave), the spec of weaves
- Specs: `specs/01-domain.md` (a task, a commitment), `specs/11-weaves.md`
  (`WEAVE-first-*`, `WEAVE-send-intent`), `specs/03-service.md`

## Context

The owner, on 2026-12-21, asked whether a card should be more than a task: "a card is supposed to
just be a way to track a thing you are doing"; "it's more a container for an idea or groups of
it"; "ideally would lead, potentially, to more cards. and they could create many records"; "a card
could be the session". Read one way, the card is a container — a session for an idea — and the
work sits inside it.

What forced the question was the weave rules, not the card. A card goes through one weave, chosen
while the card is being made, and then to its doer (`WEAVE-first-set`, `WEAVE-first-send`,
`WEAVE-first-task`). Against "a container for an idea", that reads as a card being one gate's
worth of work.

## Decision

1. **A card is a task.** One piece of an undertaking's work, which carries a commitment between
   who asked for it and who does it, and stays separate from whoever does it. That is what it is
   today, and it stays.
2. **The grouping is the graph, not a bigger card.** Ideas that group, and work that leads to more
   work, are tasks linked by `part-of` and `waits-on` — which the graph already holds and the card
   maker's `parts` call already makes. A card is not a session for an idea; a session belongs to a
   card, as it does now.
3. **The task layer is not optional.** The commitment and its allowed moves, its terms and its
   timers; the assignment that links a card to the doer that owns it; and the evidence a card
   carries — together these are the coordination product: who asked, who promised, who is late,
   whose turn it is. A container that spawned tasks would still need every one of them to carry
   these, so a container would add a level rather than remove one.
4. **A weave is a gate, and a card may go through more than one.** The choice of a gate is not one
   choice made once while the card is being made. What is today "the first weave" is the gate a
   card goes through before its doer starts — a position, not a limit. The send intent, which
   names one card and one weave (`WEAVE-send-intent`), is already general, and it is the shape the
   rest follows.

## Consequences

- `WEAVE-first-*` describes the gate a card goes through before its doer starts; it no longer reads
  as the card's one weave. The ids are kept until a spec change renames them in one commit with
  the code.
- A card that goes through several gates has more than one record over its life. Today a card's
  sends are sequential and only the latest reading is kept (`WEAVE-record-kept`, ADR 0023), so
  keeping a reading for each gate is the work that follows this decision.
- A card is in one wait at a time (`ASG-wait`). Parallel gates for one piece of work are part-cards
  today. Whether one card's waits pluralise is **not** settled here; it belongs with the spec of
  weaves.
- Nothing here changes the commitment, the assignment, the graph, or the evidence.

## Alternatives considered

- **A card as a container, with tasks inside.** Rejected: the grouping already has a home (the
  graph), and a commitment belongs to the unit of work, not to the grouping. It would add a level
  whose only content is edges the graph already has.
- **A card as a session for an idea.** Rejected for the same reason, and because a session already
  belongs to a card: a card's run has one, kept for each card, with the card's working memory.
- **Leaving the weave choice as it is.** Rejected: the send intent already takes any weave, so the
  narrowness lies in the automatic rule alone.
