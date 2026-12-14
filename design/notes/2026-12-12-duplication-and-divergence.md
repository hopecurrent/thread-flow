# Duplication and divergence: how a weave improves

**Status:** design note, draft. One principle and one small weave. It is not a spec and changes no
code. Nothing here has been run, except `stol check` on `ideas.stol.json` and on a copy of it with
one duplicated state: no fault, no warning. What is said of biology is from memory, not from a
source read for this note.

**Date:** 2026-12-12

**Companions:** `2026-12-12-weaves-that-improve-weaves.md`, which this note replaces as the way a
weave improves; `2026-12-12-weaves/ideas.stol.json`; stol's `guides/weavecode.md`.

## The principle

A weave does not improve by being rewritten. It improves the way a genome does: a part that works
is copied, the original keeps its job, and the copy is free to become something slightly different.
Parts that carry work grow copies. Parts that do not, sit, and cost nothing.

The earlier note had an editor outside the weave and a judge. This has neither. There is copying,
and there is use.

## The rules, in full

1. **Nothing is edited in place.** Every change is a copy plus a difference. What worked yesterday
   is still there today, unchanged.
2. **The parent stays behind the copy.** Ways out are tried in the order written, so the copy's way
   out goes first with a condition, and the parent's stays after it as the fallback. A record the
   copy does not fit goes where it always went.
3. **A copy diverges along something the record says.** The condition in front of a copy reads a
   field: the repository, the kind of release, the kind of idea. No field, no copy. If the
   difference between cases is not yet a field, the one job for a cheap model is to write that
   field.
4. **Growth follows use.** Each state has two counts, from the events a stol already says: records
   through it, and records through it that reached a good end with no repair. A state is copied
   only where it is busy. A copy that is never taken stays in the file and does no harm.
5. **Success accumulates where it happened.** A state keeps its own best outputs and puts them in
   its prompt as examples. No model writes anything. A copy starts with its parent's examples, then
   collects its own, and that alone makes the two diverge.
6. **Recurrence is weight.** The same idea arriving again is evidence. Like ideas are merged into
   one record and counted. Weight, not argument, is what moves an idea on.
7. **Share is earned.** Where there is traffic, a new copy takes a small share of records (a lot
   number on the record, 0 to 99) and widens it only by doing better than its parent on the same
   kind of record. Where there is little traffic, as with releases, a copy is simply on for the
   field value it names, and its proof is a replay against history.
8. **Lineage is kept.** A copy is named for its parent and its difference, `checking~worker`, and
   the idea that caused it names the copy. The file's history in git is the fossil record.
9. **Only a copy is ever removed.** Rule 2 makes that safe: take the copy out and its records fall
   through to the parent. Removal is rare. Sitting unused is the normal fate of a weak part.
10. **A model has two jobs and no others.** Reading a field off a record, and writing the
    difference for a copy. Everything else is a program.

## What a copy looks like

`sorting` in the idea weave, before and after a copy of `matching` for ideas about releases:

```json
"sorting": { "take": "sort", "move": [
  { "completed": "matching~release", "when": { "eq": ["about", "release"] } },
  { "completed": "matching" },
  { "failed": "broken" } ] }
```

`matching~release` begins as `matching`, byte for byte, with its own examples file. `stol check`
accepts the name.

## Ideas as records

The first thing to build on this is not a weave that edits weaves. It is a place where ideas land,
sort themselves, gather weight, and now and then become a copy in some weave. The owner says "add
that to the weave"; that sentence is the record.

An idea about releasing software is one of six kinds, and each kind lands as a different thing:

| kind | example | what it becomes |
|---|---|---|
| check | "the changelog must name every breaking change" | a command on a copied state that ends non-zero |
| step | "run the Worker on the laptop before tagging" | a copied state with a command, or a line in a waiting state |
| order | "bump the version before building the image" | the position of a way out |
| example | "this release note was a good one" | an entry in a state's kept examples; no model |
| warning | "last time the tag pointed at the wrong commit" | a case for `stol test`, and a check if it recurs |
| wish | "releases should feel calmer" | nothing yet. It rests until a concrete idea joins it |

### `ideas` ([`ideas.stol.json`](2026-12-12-weaves/ideas.stol.json))

| state | who | what it does | ways out |
|---|---|---|---|
| `sorting` | flash, thinking off | writes two fields: `kind`, and `about` (which weave and state, from the list of weaves) | `matching` |
| `matching` | program, then a decider | is there a held idea of the same kind, about the same place, saying the same thing? | alike: `merging`; else `resting` |
| `merging` | program | patches the older idea: weight up by one, this wording added, `push` passed on | `merged`, an end |
| `resting` | nobody | the idea sits. Most ideas stay here, and that is right | pushed by the owner, or weight of three: `shaping` |
| `shaping` | flash; a program for an example | writes the difference: the copy of the state it is about, with the idea applied | `proving` |
| `proving` | program | `stol check` and `stol test` on the weave with the copy; a check is run against past releases, by their tags | clean: `landing`; two tries spent: `unlanded`; else `shaping` |
| `landing` | program | the copy goes into the weave, in front of its parent | `landed` |
| `landed` | nobody | rests. Its copy's counts are its record | the owner regrets it: `withdrawing` |
| `withdrawing` | program | takes the copy out; the parent is still there | `withdrawn` |
| `unlanded` | nobody | rests with its faults | pushed again: `shaping` |

Why an older idea moves when a like one arrives: `merging` patches it, and a patch makes a stol try
the ways out of the record's state again. So a third arrival opens `resting`'s second way out with
no join and no timer.

### Where the loop is

1. A release runs through a release weave. Its events say what happened.
2. A program reads them and posts ideas of its own: a state that failed is a warning, a step the
   owner did by hand is a step, an output the owner let stand is an example.
3. Those meet the owner's ideas in `matching`. Alike ones merge and gain weight.
4. A heavy idea, or a pushed one, becomes a copy in the release weave.
5. The next release runs through the copy where it fits, and the parent where it does not.

The idea weave is a weave like any other, so ideas about `sorting` or `shaping` land in it as
copies too. It starts with one `shaping` for all six kinds on purpose. The first copies it grows
will likely be one `shaping` for each kind, and the weights will say which first.

## What this does not have yet

- **A release weave.** The idea weave needs something to land copies in. The first one can be the
  owner's release as it is done today, written down plainly: a few states, most of them waiting on
  the owner.
- **The commands.** `sort`, `match`, `merge`, `shape`, `prove`, `land`, `withdraw` are not written.
- **The model adapter.** `sort` and `shape` need it.

## Limits

- **Volume.** A release a week gives no numbers to share traffic by. Weight and replay against
  tags stand in. That is weaker evidence, and it is what there is.
- **A wrong merge.** Two ideas that only sound alike may be merged. The wordings are kept, so one
  can be split out again; nothing does that yet.
- **A long ladder.** Many copies in front of one parent make a long list of ways out. Nothing in
  weavecode groups them.
- **Credit.** A good end credits every state on the path, deserved or not.

## Questions for the owner

1. Is three the weight at which an idea moves by itself, or should only a push move one at first?
2. Which release does the first release weave describe: stol's?

## What this note does not settle

- the form of a state's kept examples, and how many it keeps
- what "a good end" is for a release
- whether a recombination of two unlike ideas is ever made, or only the merging of like ones
