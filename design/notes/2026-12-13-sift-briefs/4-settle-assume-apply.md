---
date: 2026-12-13
state: ready
size: S
blocked-by: []
waits-on: []
touches: [sift/leaves/settle, sift/leaves/assume, sift/leaves/apply, sift/prompts/settles.md, sift/test/settle, sift/test/apply]
---

# 4. `settle`, `assume` and `apply`: a belief against the kept decisions

For the trial the database is one folder, `SIFT_DATA/decisions/`. Previous paths and world data
come later (the plan, "Order after the trial").

## What to build

**`settle`**, a `take` on a belief.

- A lookup first, no model: the decisions that share a word of `about` or of the question, the
  common words left out, at most `SIFT_SETTLE_CANDIDATES`, default 5.
- For each, the decider is asked once, `prompts/settles.md`: does this decision answer this
  question, and with which of the readings? The first yes settles it: `answer`, `by: "decision"`,
  `decision`, its ID, and `result: "settled"`.
- None: `result: "unsettled"`, and `ask`, the question in the form "you said this; A, B, or
  neither?", made from the belief's readings by a program.

**`assume`**, a `take`: the commonest reading becomes `answer`, with `by: "assumption"`.

**`apply`**, a `run`. It writes the belief as `decisions/<id>.json` (question, answer, by, about,
date), unless `by` is `decision`. It patches each part in the belief's `parent` idea that waits
on it: the belief's ID out of `waits_on`, `beliefs_open` set to what is left, and the answer
under `settled`. An answer by the owner arrives as a patch with `answer`, `answered: true` and
`by: "owner"`.

## Done when

- A belief with a kept decision that answers it is settled with no further call, and names the
  decision.
- A belief with none is unsettled and carries `ask`.
- `apply` writes the decision and each waiting part's `beliefs_open` falls by one.
- The same question posted again after `apply` is settled by that decision.

## Corrected 2026-12-13: a conflict is kept

As written above, an answer that differs from a kept decision replaces it. Brief 8 changes that:
both are kept, and the difference becomes a belief of its own.
