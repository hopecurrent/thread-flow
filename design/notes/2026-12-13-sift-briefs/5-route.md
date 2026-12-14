---
date: 2026-12-13
state: ready
size: S
blocked-by: []
waits-on: []
touches: [sift/leaves/route, sift/leaves/keep, sift/test/route]
---

# 5. `route`: sort among a state's own ways out

The prompt is read off the weave; no file of fixed text names a state.

## What to build

**`route <state>`**, a `take`. `SIFT_WEAVE` is the weave's file.

- The options are the states `<state>`'s ways out lead to, in the order written, leaving out any
  named `waiting-…`, `held` and `broken`. For `sorting` in the trial's weave: `set-aside` and
  `matching`.
- Each option is described by the lines of `examples/<option>.jsonl`, at most
  `SIFT_ROUTE_EXAMPLES`, default 5, the oldest first, so that a new example is added at the end
  and the start of the request stays the same text: a request whose start changes is not read at
  the cache price. (Corrected 2026-12-13: this said "the newest first".) An option with no examples is described by
  its name alone.
- One request to the decider: the part, the options, and "which does it fit?". The reply is one
  option's name. The command adds it as `fits`.
- An option the weave does not have fails the command.

**`route <state> --where`**, for `compare` (brief 3): the same, for a thing on stdin; prints the
option and changes nothing.

**`keep <state>`**, a `run`: appends the record, cut to `SIFT_EXAMPLE_CHARS`, default 600, to
`examples/<state>.jsonl`. The trial calls it from `scripts/try-sift` for each part the owner lets
stand; no state of the weave runs it yet.

## Done when

- On the trial's weave, `route sorting` offers `set-aside` and `matching` and no other.
- A state added to `sorting`'s ways out is offered with no file changed but the weave.
- With examples kept for one option, the request holds them.
