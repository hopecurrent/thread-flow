---
date: 2026-12-13
state: ready
size: S
blocked-by: [1, 2, 5]
waits-on: []
touches: [sift/leaves/compare, sift/leaves/split, sift/prompts/same.md, sift/test/compare, sift/test/split]
---

# 3. `compare` and `split`: parts and beliefs from the readings

The hardest command of the trial (the plan, "Limits").

## What to build

**`compare`**, a `take` on the idea. It fetches the idea's readings from the stol.

- **Things.** Two `things` of different readings are the same thing when the decider says so:
  one yes-or-no request for a pair, `prompts/same.md`. A thing every reading has is a part with
  no open belief.
- **Differences.** A thing some readings have and others lack, or have with another `kind` or
  `about`, is a difference. For each, `compare` asks `route` (brief 5) where the thing would go
  under each reading. The same state under every reading: the commonest reading is taken and no
  belief is made. Different states: a belief, `{question, readings: [...], about}`, and the thing
  is a part that waits on it.
- **What is taken for granted.** Each sentence of `takes_for_granted` that at least two readings
  share is a belief, `{question: "<the sentence>: true?"}`. Parts of the idea wait on it.
- It adds `parts` and `beliefs` to the record, each belief with the indices of the parts that
  wait on it.

**`split`**, a `run`. It posts each belief into `settling` and each part into `sorting`, each with
`parent`; a part with `beliefs_open`, the number of beliefs it waits on, and `waits_on`, their
IDs. It patches the idea with the IDs made.

## Done when

- Three readings that agree give parts and no belief.
- A thing two readings route to different states gives one belief and a part that waits on it.
- A thing readings differ on but route alike gives a part and no belief.
- `split` posts each into its state, and the idea names what was made.
