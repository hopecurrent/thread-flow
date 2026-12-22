# 0035. Practice is parked, and the composition unit is undesigned

- Status: Accepted
- Date: 2026-12-21
- Affects: the domain (`practice.rs`), the service, the spec of practices
- Specs: `PRAC-role`, `PRAC-routine`, `PRAC-step`

## Context

The owner, on 2026-12-21:

> no, practice was something else. and designed before we'd gotten any cards working. it was just
> re-usable processes. like you said, a saved "multi-card" thing. but not really needed now.

> sure. mark as parked pending re-evaluation.

What practice is. `crates/domain/src/practice.rs` — 705 lines, 75 public items — a versioned body:
roles and what a character in one must be able to do; character templates at a version; what it
requires from a workspace (a tree, with a gate when the requirement says so; a mailbox; a budget);
policy rules it imports, whose ids the ledger can name; and steps — each with a name, what the card
promises, who does it, what it asks, what a draft must cite, **who checks it** (`person`, `gate` or
`none`), the step before it and the next — plus "a reusable sequence inside a practice". A card
carries `practice: Option<PracticeRef>`, which is `{ practice, version, routine }`.

The evidence that it never reached anyone. There is no practice in `app/generated` (the protocol
types) and none in `app/screens`. No screen shows one; no call makes one; no person has seen one. It
is reachable only from code: `crates/service/src/{practice,cards,attention,outside,lib}.rs`,
`crates/server/src/{doers,folder}.rs`, and `crates/ports/src/store.rs`.

Why this is worth a decision rather than a shrug. Practice is the shape a reader would most
naturally mistake for the thing the owner is asking for — a way to keep a reusable process over
cards. That mistake was made today, while this note was being written. It is not that thing, and it
is not needed now.

## Decision

1. **Practice is parked, pending re-evaluation.** It stays where it is and nothing new is built on
   it. It is not removed now because it is touched by the card, attention, doer and store paths, so
   something may quietly depend on it. Parking costs nothing; deleting on a hunch risks a broken
   desktop for a benefit parking already gives.
2. **The composition unit is undesigned, and it is not a practice.** The owner's words: "cards to me
   are possibly a temporary weave of other cards/weaves. i'll have to play with it once we get it up
   and running." So the thing that weaves processes together is a card, and it is temporary — an
   arrangement made for one job, not a stored routine. It is to be designed while it is used, not
   before.
3. **What settles practice cheaply.** A small task: establish whether anything behaves differently
   because a card carries a practice — does a practice change a card's doer, its terms, or what a
   draft must cite, and is there a test that shows it? If nothing does, it is inert and may be
   removed, taking `RequiredKind::Folder` with it — one of the four things ADR 0034 must remove. If
   something does, that something is load-bearing and moves first.

## Consequences

- A reader who wants to add "a reusable process over cards" meets this decision before building on
  practice.
- The domain is smaller by one plan rather than by one module.
- The composition question stays open on purpose, and its answer will come from using the loop rather
  than from designing ahead of it.

## Alternatives considered

- **Remove practice now.** Rejected as a hunch. The assignment and store paths reference it; being
  wrong costs a broken desktop, and parking already gives the benefit.
- **Build the composition unit on practice.** Rejected, on the owner's own distinction: practice is a
  saved multi-card process and is not needed now, while the composition unit is a card and is
  temporary. Different things.
