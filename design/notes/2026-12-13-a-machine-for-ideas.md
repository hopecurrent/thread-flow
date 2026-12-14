# A machine for ideas: the plan

**Status:** design note, draft. One plan, one weave, and what a first trial needs. It is not a spec
and changes no code. Nothing here has been run, except `stol check` on `sift.stol.json`: no fault,
no warning. No command the weave names is written.

**Date:** 2026-12-13

**Companions:** `2026-12-12-duplication-and-divergence.md`, whose ten rules stand and whose `ideas`
weave this note's `sift` replaces; `2026-12-12-weaves-that-improve-weaves.md`, whose gate is kept
for later and whose improver is dropped; `2026-12-12-weaves/sift.stol.json`.

## What the machine is for

An idea, as it is said, is a mixture. On average it holds two or three concrete things that belong,
one that is slightly off, and a good deal of false premise or misunderstanding. The machine turns
that mixture into things of value, and gets better at doing so by use.

The first ground it works is the owner's own process for releasing software: "add that to the
weave" is how it is driven.

## The six ideas the plan rests on

1. **A move may make records.** One record has one state, so one fate. A mixture has several. The
   idea is split, and each part is its own record with its own fate. Split, duplicate and combine
   are one thing: a move that makes records.
2. **Parts recur; whole ideas do not.** Like parts merge and gain weight. Weight, not argument,
   moves a part on. Nothing is visible to accumulate until an idea is split.
3. **Unresolved beliefs are records too.** Where readings of an idea differ, and the difference
   changes where a part would go, that is a belief to settle. The database settles it where it
   can: previous decisions, previous paths through the weave, and world data. The owner is asked
   only what nothing else settles. An answer is kept as a decision, so it is settled next time
   without asking.
4. **A weave is entered at any state.** A part is posted straight into the state it fits. The
   weave is flows, not a line.
5. **Duplication and divergence.** A state that leads to value is copied, and the copy is altered
   slightly or simply kept as a second so that both can be tried. Nothing is edited in place; the
   parent stays behind the copy. Weak parts sit.
6. **The prompt is read off the weave.** A sorting question is "which of these does this fit?",
   and the options are the state's own ways out, each described by the examples kept at the state
   it leads to. A state keeps its best outputs as its examples. So the prompts change as the weave
   changes shape, with nobody writing them.

## The weave: `sift` ([`sift.stol.json`](2026-12-12-weaves/sift.stol.json))

One weave holds four kinds of record. Each kind enters at its own state.

**An idea**, as said. Enters at `arriving`.

| state | who | what it does | ways out |
|---|---|---|---|
| `arriving` | program | posts a copy of the idea into every reader state: `reading` and each copy of it | `gathering` |
| `gathering` | program | counts the readings still out | none left: `comparing`; else waits a minute and counts again |
| `comparing` | program, then a decider | where the readings agree, those are parts. Where they differ, and the readings would send a part to different states, that is a belief | `splitting` |
| `splitting` | program | posts each part into `sorting` and each belief into `settling`, each naming the idea | `split`, where the idea rests as the envelope |

**A reading.** Enters at `reading`, or at a copy of it.

| state | who | what it does | ways out |
|---|---|---|---|
| `reading` | flash | one reading of the idea: the concrete things in it, and what it takes for granted. Its prompt is its own kept examples | `read` |

Copies of `reading` are how the readers come to differ. One reader with one prompt would share
one misunderstanding, nothing would disagree, and nothing would be asked.

**A belief.** Enters at `settling`.

| state | who | what it does | ways out |
|---|---|---|---|
| `settling` | program, then a decider | asks the database: a previous decision, a previous path, world data, or a program that can simply check | settled: `applying`; else `asking` |
| `asking` | nobody | rests. The question is "you said this; A, B, or neither?" | answered: `applying`; three days: `assuming` |
| `assuming` | program | the likeliest reading goes ahead, recorded as an assumption | `applying` |
| `applying` | program | patches the parts that wait on this belief, and keeps the answer as a decision | `kept` |
| `kept` | nobody | rests | overturned later: `applying` again, so the parts are revisited |

**A part.** Enters at `sorting`.

| state | who | what it does | ways out |
|---|---|---|---|
| `sorting` | a decider | "which of these does it fit?", read off this state's ways out | a belief still open: `held`; fits nothing yet: `set-aside`; else `matching` |
| `held` | nobody | rests until its beliefs are settled; the patch from `applying` wakes it | `sorting` |
| `set-aside` | nobody | false premises and misfits rest here and gain weight like anything else | weight of three: `sorting` |
| `matching` | program, then a decider | is a like part already held? | alike: `merging`; else `resting` |
| `merging` | program | patches the older part: weight up, this wording added | `merged` |
| `resting` | nobody | most parts stay here, and that is right | pushed by the owner, or weight of three: `shaping` |
| `shaping`, `proving`, `landing` | flash, then programs | the part becomes a copy of the state it is about, is checked, and goes in front of its parent | `landed`, or `unlanded` with its faults |
| `landed` | nobody | rests | regretted: `withdrawing`, which takes the copy out |

A misunderstanding that keeps recurring in `set-aside` is pointing at the thing misunderstood: a
name, a doc, a default. At weight three it is sorted again as an idea about that thing.

## The layer above weavecode

Weavecode says where a record may go. This machine needs four things that are not that, and they
are the same for any weave that grows this way. They belong above weavecode, and thread-flow is
the natural owner.

| what | what it is | exists today? |
|---|---|---|
| general commands | `fan` (post copies into a state and its copies), `children` (count those still out), `route` (sort among a state's own ways out), `match` and `merge`, `settle` (ask the database), `keep` (add an output to a state's examples). Written once, named by any weave, each told its state as an argument | no |
| fields every record carries | `is` (idea, reading, belief, part), `parent`, `kind`, `about`, `weight`, `beliefs_open` | a convention; `says.trace` already carries them on every event |
| the copy tool | copy a state in a weave file, put the copy's way out in front of its parent's, name it `parent~difference`, start its examples from the parent's; and take a copy out | no |
| the database | decisions (answers kept), paths (which walk a kind of part took, and how it ended), a state's examples, and world data | events reach a file or ClickHouse today; the rest is not built |

Three things would be better said in weavecode itself, and are asks of stol, none needed for a
first trial:

- **A move that makes records**, written in the weave, so `stol check` sees which states make
  records and where they enter. Today a command posts to its own stol and the weave does not show
  it.
- **A join.** `gathering` asks every minute. A way out that opens when the records naming this one
  have all ended would replace the asking.
- **The weave's SHA-256 on every event**, so one shape of the weave can be told from the next.

## How far a first trial is

**There today, checked in this session:**

- a stol built from the checkout runs a weave on the laptop, with `stol check` and `stol test`;
- a record may be posted into any state, and a patch makes its ways out be tried again;
- a command may be a list, so a general command can be told its state;
- events go to a file;
- the design loop's `lib/ask-model` is written and has a test: it calls a model through an
  OpenRouter-shaped address, never pays twice for one text, writes each cost, and holds a daily
  limit. Whether it runs unchanged against DeepSeek's own address was not tried.

**Missing for a first trial:** six small commands, each about the size of one of the design loop's
leaves, and one script.

| command | model? |
|---|---|
| `read` | flash |
| `fan` and `children` | no |
| `compare` and `split` | a decider for the differences |
| `settle` | a lookup in a folder of decisions, then a decider |
| `route` | a decider |
| `match` and `merge` | a lookup, then a decider |

Plus `scripts/try-sift`: starts the stol, posts each idea of a file, and prints what became of
each: its parts, its beliefs, what was settled without the owner, what merged.

**Left out of the first trial on purpose:** `shaping` to `landing`, the copy tool, a release
weave, ClickHouse, and copies of `reading` (the trial uses one `reading` state asked three times
with different examples; that is the cheapest stand-in, and it is weaker).

**What the trial is:** thirty real ideas of the owner's about releasing software, typed as they
come. It answers three things, by eye and by count:

1. Are the parts and the beliefs the right ones?
2. How many beliefs were settled without the owner, and does that share rise from the first ten
   ideas to the last ten?
3. Do parts merge: does weight appear at all in thirty ideas?

The cost is cents at flash's prices. The owner's key is the one thing only the owner can supply.

## Order after the trial

1. The release weave: the owner's release as done today, written plainly, mostly waiting states.
2. `shaping` to `landing` and the copy tool, so a heavy part becomes a copy in it.
3. A program that turns a release's own events into ideas, which closes the loop.
4. Copies of `reading`, and two records down two copies, once there is something to compare.
5. The gate of the earlier note, when generated text is what the machine makes.

## Limits

- **`compare` is the hardest command.** Deciding that a difference between readings "changes
  where a part would go" needs each reading routed, which is several decider calls for an idea.
- **A wrong merge** hides a distinct part inside another. The wordings are kept; nothing splits
  them yet.
- **Weight of three is a guess,** as are three readings, the minute and the three days.
- **Thirty ideas is small.** It shows whether the machine does anything sensible, not whether it
  improves.

## Questions for the owner

1. Is the key for the trial OpenRouter's, as `lib/ask-model` expects, or DeepSeek's own?
2. Are the thirty ideas written fresh, or taken from what has already been said in past sessions?

## What this note does not settle

- where the general commands live: thread-flow, stol's examples, or a repository of their own
- the form of a decision in the database, and how like questions are found
- what "leads to value" is counted as, beyond "landed and not regretted"
- whether a belief settled by world data is trusted as much as one settled by a previous decision
