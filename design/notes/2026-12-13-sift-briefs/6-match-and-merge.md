---
date: 2026-12-13
state: ready
size: S
blocked-by: []
waits-on: []
touches: [sift/leaves/match, sift/leaves/merge, sift/prompts/alike.md, sift/test/match, sift/test/merge]
---

# 6. `match` and `merge`: a like part gains weight

## What to build

**`match`**, a `take` on a part.

- A lookup first, no model: the parts held in `resting`, `set-aside` and `landed` with the same
  `kind` and `about`, at most `SIFT_MATCH_CANDIDATES`, default 5, the heaviest first. Not the
  part itself, and not a part of the same `parent`.
- For each, the decider is asked once, `prompts/alike.md`: do these two say the same thing? The
  first yes: `result: "alike"` and `into`, that part's ID. None: `result: "new"`.

**`merge`**, a `run`. It patches the part named by `into`: `weight` up by this part's weight,
this part's `says` added to `wordings`, this part's ID added to `merged_from`, and `push` set if
this part has it. The patch makes the stol try that part's ways out again, which is what moves a
part of weight three out of `resting`.

## Done when

- A part like a resting one is `alike` and names it; an unlike one is `new`.
- After `merge` the older part has the weight of both and both wordings.
- A third like part moves the older one from `resting` to `shaping`. For the trial `shaping` is a
  stand-in that prints the record unchanged.
