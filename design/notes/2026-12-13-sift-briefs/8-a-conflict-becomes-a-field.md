---
date: 2026-12-13
state: ready
size: S
blocked-by: [4, 7]
waits-on: []
touches: [sift/leaves/mark, sift/leaves/apply, sift/leaves/settle, sift/leaves/conflict, sift/scripts/try-sift, sift/sift.stol.json, sift/test/mark, sift/test/conflict]
---

# 8. A conflict becomes a field

The owner, 2026-12-13, of "internal conflict becomes a field, and then copies diverge along it":
"i want to know, is that being implemented and how". It was not. As brief 4 is written, a kept
decision answers a like question for ever, and an answer that differs replaces it. This brief
keeps the conflict and turns it into a condition on a decision. A copy of a state along the field
is later work: it needs the copy tool.

## The ground decides, not the answer

The owner, 2026-12-13: "the model just needs to remember the human could be making up nonsense.
ground truths always connect to... the ground. the task at hand. which connect to the human's
purpose. and that doesn't change quickly very often in life."

So an answer by the owner is a claim, like a reading. It is the strongest claim there is where
nothing can be checked, and it loses to a check that can be run. Three things follow:

- **A purpose is kept, and changes slowly.** `SIFT_DATA/purposes/<project>.md` holds, for a
  project, what the owner is trying to do, in the owner's words, a few lines. It is written by the
  owner and by nothing else. Every decision names the task it was made for (`about`) and the
  project whose purpose it serves.
- **A conflict goes to the ground first.** Before anyone is asked which mark matters, the conflict
  is settled against the task and the purpose: a program that can check either answer; then one
  request to the decider with the two answers, the task, and the purpose: "which of these serves
  this purpose in this task, or do both?". "Both" is what makes a condition worth looking for.
- **One answer that serves the purpose and one that does not is not a field.** The one that does
  not is retired, with the reason, whichever is newer. The owner may overturn that; a second
  overturn of the same decision is what is put to the owner as a question.

## What to build

**1. Every record carries its context.** `mark`, a program, no model, run on an idea before it is
fanned out. It adds `context`:

| mark | what it is |
|---|---|
| `project` | the idea's `project`, when the post gave one |
| `hour`, `weekday` | when the idea arrived, local time |
| `length` | `short`, `medium` or `long`: under 200 characters, under 800, or more |
| `pushed` | whether the idea came with `push` |
| `stage` | the idea's `stage`, when the post gave one: for a release, `before-tag` or `after-tag` |

`split` copies `context` onto each part and belief. `apply` writes it into the decision it keeps.
The weave gains one state, `marking`, as its start, whose `take` is `mark` and whose way out is
`arriving`.

**2. A conflict is kept.** A conflict is an answer by the owner to a belief for which a kept
decision gives another answer: the owner overturns a belief in `kept`, or answers one in `asking`
that `settle` left unsettled for want of a clean match. `apply` then keeps both decisions, each
with its context, marks them `conflicts_with` each other, and posts a belief into `settling` with
`is: "belief"`, `conflict: true` and both decisions' IDs.

**3. The conflict's belief goes to the ground, then is asked.** `settle`, for a belief with
`conflict: true`, first does what "The ground decides" says: a check, then the decider with the
task and the purpose. One answer serves and the other does not: the other is retired, the belief
is settled, `by: "purpose"`, and no one is asked. Both serve, or the decider cannot say: the
belief goes to `asking`, with `ask` made by a program: the two answers, and as options each mark
whose value differs between the two contexts, then "I changed my mind". `conflict`, a `run` in
place of `apply` for such a belief:

- "I changed my mind": the older decision is retired; it is kept in its file with `retired` and
  is no longer a candidate.
- a mark: the two become one decision with a condition, `{question, about, on: "<mark>", answers:
  {"<value>": "<answer>", "<value>": "<answer>"}}`.

The weave gains the state `resolving`, which runs `conflict`, and a way out of `asking` to it for
a belief with `conflict: true`, written before the way out to `applying`.

**4. `settle` reads the condition.** A decision with `on` answers a question only when the
belief's `context` has one of its values for that mark, and with that value's answer. A value it
does not have leaves the belief unsettled, and the owner's answer adds that value.

**5. The report** of `scripts/try-sift` lists the conflicts: the two answers, the mark named, and
the decisions that now carry a condition.

## Done when

- An idea posted at one `stage` and the same idea at another carry different `context`.
- An owner's answer against a kept decision leaves both kept and one conflict belief in `asking`,
  whose options are the marks that differ and "I changed my mind".
- A conflict in which the decider says one answer serves the purpose is settled with no one asked,
  the other answer is retired with the reason, and that holds when the retired one is the newer.
- A conflict in which both serve reaches `asking`.
- "I changed my mind" retires the older decision, and the question is next settled by the newer.
- Naming a mark gives one decision with a condition; the question is then settled one way under
  one value and the other way under the other, with no one asked.
- A third value of the mark leaves the belief unsettled.
- `stol check` gives no fault on the weave, and `test/sift` still passes.

## Not in this brief

- a decider that writes softer marks, such as whether an idea reads as hurried;
- a program that finds the separating mark from many answers without asking;
- a copy of a state along a mark, which waits for the copy tool.
