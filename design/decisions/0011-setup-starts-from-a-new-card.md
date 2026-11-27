# 0011. Setup starts from a new card, not a seeded one

- Status: Accepted
- Date: 2026-11-27
- Supersedes: 0010 in part (the seeded setup card)
- Affects: screens, core, program, guide
- Specs: `specs/03-the-core.md`, `specs/06-resources.md`

## Context

0010 made setup a seeded card. That is too rigid before we know what a fresh install needs:
different installs need different first work, and a fixed setup card assumes every person is setting
up the same thing. It also adds a special object the list, the attention rail and the status screen
must learn to ignore.

The first question a person meets should be the product's own question, not a wizard's.

## Decision

1. **The first page asks, "What do you want to do?"** It is the ordinary new-card question. The
   person starts a card the same way they will start every card after it.
2. **There is no seeded setup card.** The app seeds no card and no special object.
3. **A card is written before it runs.** The card the person starts from the question is written to
   the store at once, before the card maker's run. A half-done card is never memory-only; it
   survives a restart and is there when the person comes back.
4. **Setup is a mode of a card, not a separate thing.** When the person's card is about setup, the
   Concierge can be its doer. The checklist, the scripted first mile, and the tests from 0010 still
   apply to that card. They do not require a seeded card.
5. **Suggestions come later.** A fresh install may suggest connecting email or a model once we know
   what the install holds. A suggestion is a proposal on the card, not a wizard step.

## Consequences

- The first-run experience is the same card flow as the rest of the product.
- The list, the rail and the status screen need no special case for a setup card.
- A card made from the first question is durable from the moment it is made.
- The Concierge's setup script becomes a property of a card's conversation and notes, not of a
  global onboarding state.

## Open

- How a card is recognised as a setup card: by the Concierge's presence, by a note, or by the
  first words from the person. It does not need a store kind until a second consumer needs it.
