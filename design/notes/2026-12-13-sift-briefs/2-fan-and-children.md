---
date: 2026-12-13
state: ready
size: XS
blocked-by: []
waits-on: []
touches: [sift/leaves/fan, sift/leaves/children, sift/test/fan, sift/test/children]
---

# 2. `fan` and `children`: copies out, and the count still out

## What to build

**`fan <state>`**, a `run`. It posts a copy of the record into `<state>` and into every state of
the weave named `<state>~…`, each copy with `is: "reading"`, `parent` and `text`. `SIFT_WEAVE` is
the weave's file. `SIFT_READINGS`, default 3, is how many copies go into each such state; the
copy's `lot`, 1 to that number, tells `read` nothing and is there so the copies are not one text
to the answer store.

**`children <state>`**, a `query`. It asks the stol for the records that name this one as
`parent`, and prints `{"left": N}`: how many are not yet in `<state>`.

## Done when

- `fan reading` on a weave with `reading` and `reading~terse` posts `SIFT_READINGS` copies into
  each.
- `children read` prints `{"left": 0}` once every copy is in `read`, and more before.
