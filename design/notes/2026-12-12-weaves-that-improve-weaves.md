# A gate for generation, and weaves that improve under guidance

**Status:** design note, draft. Proposes two weaves to try first and three for later. It is not a
spec and changes no code. Nothing here has been run, except `stol check` on the five weave files:
no fault, and one expected warning (`gate`'s `sweeping` is reached only by a post that names it).
Every cost below is arithmetic from published prices, not a measurement.

**Date:** 2026-12-12

**Companions:** `design/notes/2026-11-30-exchange.md`, `design/notes/2026-11-30-issue-workflow.md`,
`design/notes/2026-12-12-weaves/`, stol's `guides/weavecode.md`, the design loop's `lib/ask-model`.

## What this note is

The model budget is small. The aim is that stol and weavecode
replace turn-by-turn dialogue with an expensive model.

The aim is not a weave designed once by an expensive model and then run. It is a first weave,
plain and small, that improves well under the owner's guidance and keeps improving. The owner's
attention goes to the gate: the owner and the cheap model build it together, one criterion at a
time. Everything else serves that.

A stol holds records, each in one state of a weave. A weave is JSON data: states, one command per
state (`run`, `take` or `query`), ordered ways out (`completed`, `failed`, `when`, `after`,
`otherwise`), and `say`. Which model a state uses is the threading's business, not the weave's.

The note first gives the gate and the two weaves to try, then what to build first, then three
weaves kept for later, and the rules and facts around them. An earlier draft of this note designed
an experiment on reusing repeated branches. The owner dropped it, 2026-12-12: its test set would
have shown repeats almost by construction.

## The owner's rules

The owner, 2026-12-12: "i would never want to see a drawing. possibly reply a few interactions
with the new weave, that's it. approval is not the flow. guiding, giving refinement criteria sure.
the program must know how to get through the gate. trust the human to make the gate better if it's
not at first."

As design rules:

- No state waits for approval. Work goes on.
- The person is a source in the threading: slow and costly. For small things they are last on the
  ladder (knowledge, then search, then cheap reasoning, then pro, then the person). A question is
  asked early when its answer changes the route and the work behind it is large.
- A question to the person is its own record, kept, so it is never asked twice.
- Silence has a default. Each wait has an `after`, and work goes on with a recorded assumption.
- Questions asked per objective is a cost, to be driven down like any other.
- The person guides by changing the gate (criteria and cases). Nothing else needs them.

## The gate

The gate is how generation is held to a standard: tone, rigor, shape. It is a list of criteria,
kept apart from every weave and prompt, with one SHA-256 for the whole list. Only the owner's
words add to it or change it.

### A criterion

| part | what it holds |
|---|---|
| `says` | the rule as one plain sentence, close to the owner's own words |
| `judged_by` | `program` or `decider` |
| `check` | for a program: a Vale rule, a `jq` filter, a pattern, a lookup. For a decider: one yes-or-no question |
| `fails` | outputs that must fail it; the first is the output the owner commented on |
| `passes` | outputs that must pass it: ones the owner saw and let stand |
| `from` | the owner's comment that made it, and the date |

A criterion with no failing example is not admitted. The examples are its cases for ever: no
change to the gate, a prompt or a weave may make a `fails` example pass.

### The rungs, cheapest first

A fault at one rung stops the output there; the rungs after it cost nothing.

| rung | judged by | what it holds an output to |
|---|---|---|
| shape | program | the reply's schema, its length, its sections, its required parts |
| words | program (Vale) | tone, for the most part: banned and retired words, hype, hedges, sentence length, the glossary's terms. "Say expensive, never dear" lives here |
| grounding | program | rigor: every claim names a known; a quote is in its source byte for byte; a path, a command, an ID exists; a number is in the source; a claim with no source says it is unobserved |
| judging | decider | what no program can read: "does this sentence claim more than its source says?", "does this answer the question asked?" One criterion a call, thinking off |

Three rules keep the decider rung honest:

- **A decider quotes the words it faults.** A program checks the quote is in the output. A fault
  with no real quote is thrown away.
- **A decider is tested on its own examples first.** One that gets its `fails` or `passes` wrong is
  not admitted.
- **A criterion moves down when it can.** A decider criterion that a word list or a pattern can
  hold becomes a program criterion. Tone mostly ends up as programs; rigor mostly as grounding.

### What a fault is, and what it does

A fault is the criterion, the quoted words, and the criterion's sentence. The repair request holds
the faults and the lines they name, and nothing else. A criterion that faults first drafts often is
written into the generator's fixed text, so the draft is right the first time more often. That is
how the prompt is built: from the gate, not by hand.

## The two weaves to try first

### `write` ([`write.stol.json`](2026-12-12-weaves/write.stol.json)): generation behind the gate

| state | who | what it does | ways out |
|---|---|---|---|
| `gathering` | program | the knowns for this request, and the gate's criteria, go on the record | `drafting` |
| `drafting` | flash | one request: the fixed text with the gate's sentences first, then the knowns | `shape` |
| `shape`, `words`, `grounding` | program | one rung each | a fault: `faulted`; else the next rung |
| `judging` | decider | the decider criteria, one a call | a fault: `faulted`; else `keeping` |
| `faulted` | `when` only | counts | under two repairs: `repairing`; not yet raised: `raising`; else `stuck` |
| `repairing` | flash | the faults and the lines they name | `shape` |
| `raising` | pro, once | the same request, for a draft flash could not mend | `shape` |
| `keeping` | program | keeps the output, every call and every verdict, with the gate's SHA | `out` |
| `out`, `stuck` | nobody | rest. The output is there to read | the owner's comment: `handing` |
| `handing` | program | posts the comment and the output to `gate` | `noted` |

Nothing waits for the owner. A comment is a `PATCH`; it is optional, and it is the only thing the
owner does.

### `gate` ([`gate.stol.json`](2026-12-12-weaves/gate.stol.json)): the gate grows

The record is one comment on one output.

| state | who | what it does | ways out |
|---|---|---|---|
| `reading` | flash | turns the comment into a candidate criterion: the sentence, the words of the output it is about, program or decider. Or says it did not understand, and what it did understand | unclear: `not-understood`; else `writing` |
| `writing` | flash | writes the check, or narrows it after a failed proof | `proving` |
| `proving` | program | the check must fail the output commented on, and pass the outputs the owner let stand | both hold: `breaking`; three tries spent: `unproven`; else `writing` |
| `breaking` | program | damages good outputs in the way the criterion forbids; the check must catch each | none slipped: `admitting`; three tries spent: `unproven`; else `writing` |
| `admitting` | program | the criterion and its examples join the gate | `admitted` |
| `not-understood`, `unproven` | nobody | rest, and say what was understood or what failed | a further comment: `reading` |
| `sweeping` | program | reached by a post that names it: damages kept outputs against every criterion and counts what slipped | `swept` |

No one approves a criterion. It is admitted when it reproduces the owner's verdict on the example
and breaks nothing the owner let stand. Whether flash understood is not asked; it is shown by
`proving`.

## Gaming the gate, and learning from it fast

A generator, or a later improver, will pass the gate by the cheapest route. That is not all bad:
each time it does, it shows where the gate is weak. The work is to make that visible early and
cheap.

- **Escapes are the gate's score.** An output that passed and that the owner then commented on is
  an escape. Escapes per hundred outputs is the one number for the gate, and it should fall.
- **Breaking tests the gate with no one watching.** `breaking` and `sweeping` damage good outputs
  by program (a hype word put in, a source taken out, a number changed) and count what slips. A
  criterion that catches little is weak, and that is known before any real output escapes.
- **Examples never leave.** Every `fails` example stays a case. A change that makes one pass is
  refused by a program.
- **Some outputs are held back.** A change to a prompt or a weave is judged on outputs it was not
  tuned on.
- **A few outputs, before and after.** When something changes, the owner may read a few outputs
  from each side. A comment there is a new criterion.
- **A branch is kept with what it was true of.** A kept outcome names the commit and the files; a
  changed file means ask again.

## What to build first

In this order, and nothing further until each has run on real work:

1. The model adapter: `deepseek-flash`, thinking off, the answer store, the cost rows, fixed text
   first.
2. `write`, on one kind of text the owner makes often, with a gate of a few criteria the owner
   already has: the banned words, the glossary's retired words, "a claim names its source".
3. `gate`, so that a comment becomes a criterion.
4. The record-keeping below, from the first run.
5. The design loop's brief 34, the comparison of cheap models, which is written and capped.

`door`, `make` and `improve` wait. While records are few, a replay script and a change to the
threading, done by hand, give most of what `improve` would.

## Later: three more weaves

These were sketched first. They are kept as sketches for when there are records enough to judge a
change by. Two things in them are now out of date: in `make`, flash writes the first gate alone,
where the owner now builds it with flash through `gate`; and the person is asked "last", where a
question should be asked early when the answer changes the route and the work behind it is large.


Who: "program" is a plain command, "flash" and "pro" are the two DeepSeek models, "large model" is
whatever the threading binds for one-off solving, "the person" is the owner.

### `door` ([`door.stol.json`](2026-12-12-weaves/door.stol.json))

A request comes in. If a weave fits, it goes there. If not, a large model solves it once, the
episode is kept, and a kind that keeps coming back is offered to `make`.

| state | who | what it does | ways out |
|---|---|---|---|
| `routing` | program, then flash | finds a weave that fits the request | `match` is `fits`: `handing`; else `solving`; failed: `broken` |
| `handing` | program | hands the record to that weave | `handed` (says `handed`); failed: `unsent` |
| `solving` | large model | solves it once; keeps the episode | `result` is `waiting`: `waiting-solving`; else `counting` (says `unfitted`); failed: `broken` |
| `waiting-solving` | none | waits on a slow source | after 1h: `solving` |
| `counting` | program | counts unfitted requests of this kind | count ≥ 3: `offering`; else or failed: `answered` |
| `offering` | program | offers the kind to `make` | `offered`; failed: `answered` |

### `make` ([`make.stol.json`](2026-12-12-weaves/make.stol.json))

The weave that makes weaves.

| state | who | what it does | ways out |
|---|---|---|---|
| `gathering` | program | puts every weave in the library on the record, with prompts, cases and numbers | `matching`; failed: `broken` |
| `matching` | flash | asks whether an existing weave fits | `fits`: `fitted` (says `fitted`); else `framing` |
| `framing` | flash | writes the first gate itself, criteria and cases, and asks nobody | `drafting` |
| `drafting` | pro, once | drafts the weave and its prompts | `waiting`: `waiting-drafting`; else `checking` |
| `checking` | program | `stol check`, `stol test` | no faults: `trying`; mends ≥ 3: `stuck`; else `mending` |
| `mending` | flash | mends the faults found | `checking` |
| `trying` | flash | runs the new weave on a few real records; the interactions go on the record | `waiting`: `waiting-trying`; else `gating` |
| `gating` | programs, then deciders | judge the interactions against the criteria | no faults: `keeping`; mends ≥ 3: `stuck`; else `mending` |
| `keeping` | program | adds the weave to the library | `kept` (says `made`); failed: `unkept` |
| `kept`, `stuck` | none | rest | `refine` is true: `refining` |
| `refining` | flash | turns the person's guidance into a new criterion or case in the gate | `drafting` |

Every failed command goes to `broken`. The library is the fixed text at the front of every request
`make` sends, so after the first request it is read at the cache price. The person's guidance
arrives as a PATCH that sets `refine: true`; that is the only place they enter.

### `improve` ([`improve.stol.json`](2026-12-12-weaves/improve.stol.json))

The general improvement weave. It may edit any weave, itself included.

| state | who | what it does | ways out |
|---|---|---|---|
| `observing` | program | reads the numbers of a weave | `finding` is `none`: `nothing-to-do`; else `recalling` |
| `recalling` | program | was this change tried before, here or on a like weave? | tried: `rejected`; else `proposing` |
| `proposing` | flash, or pro for a split | proposes one change: demote a state to a cheaper model, drop a check, add a rung, split a state, reword a prompt | `waiting`: `waiting-proposing`; else `checking` |
| `checking` | program | checks the candidate | touches the gate: `rejecting`; no faults: `replaying`; tries ≥ 2: `rejecting`; else `backtracking` |
| `backtracking` | flash | reads its own log and says what went wrong | `proposing` |
| `replaying` | program | runs kept records through the candidate, stored answers reused | `waiting`: `waiting-replaying`; else `examining` |
| `examining` | none (`when` only) | pass rate down, questions up, or cost ratio ≥ 1 | `rejecting`; otherwise `adopting` |
| `adopting` | program | puts the candidate in place | `watching` (says `adopted`) |
| `watching` | program | reads live numbers | worse: `reverting`; enough seen: `settled`; else `resting` (1h) |
| `reverting` | program | undoes the change, unasked | `rejecting` (says `reverted`) |
| `rejecting` | program | remembers the change and why | `rejected` (says `rejected`) |

A failed command goes to `broken`, or to `unkept` from `adopting`, `reverting` and `rejecting`;
a failed `watching` rests. Self-edit is safe enough for a sketch because: it cannot touch the gate; the running version judges
the new one; adoption is watched and undone unasked; and only one self-edit runs at a time (the
last is a threading rule, not in the weave).

## What any weave must record for an improver

stol's six events already carry the trace, each command's exit, its stderr and its duration, to
ClickHouse. Missing:

- Shared record fields, written by one helper: `kind`, `parent`; `calls` (state, prompt file and
  its hash, model, tokens in and out, cache hits, cost, stored-answer key); `gate` (criterion,
  judged by program or decider, verdict, fault); `asks`; `assumptions`.
- A program that adds those to `says.trace`, and a `say` at each end, without changing any move.
- The record as first posted, and every answer stored by key, so a record can be replayed.
- A late verdict written against the record's ID.

Two asks of stol: the weave's SHA-256 on every event (today only `GET /health` has it), and a join
(a way out that opens when every record naming this one is in a listed state).

## Guidelines for writing a weave

- One question per model state, with a reply schema, and the fixed text first.
- Program before model, cheap before expensive, the person last.
- Every model state is followed by a gate with at least one program check.
- Ways out make the decisions, by reading a word the command left on the record.
- Every loop has a count and a "spent" way out. Every wait has an `after` and a default.
- Ends are named for outcomes. `broken`, `rejected` and `stuck` are kept apart.
- A command writes only its own fields and never names a model.
- States are small enough to demote one at a time. Cases cover every way out.
- The gate (criteria and cases) is kept apart from the weave and the prompts. Only the person
  changes it.

Techniques that use many records: fan out and count agreement; a claim is a record; a refuter
record argues against it; a probe goes first; an assumption is a record, and when it is refuted its
dependents are patched and their ways out retried; a deadline is a way out; shadow records run
through two versions at once.

## Research

Ebouky et al., ["Eliciting Reasoning in Language Models with Cognitive
Tools"](https://arxiv.org/html/2506.12115), split reasoning into four tools, each a separate call
that sees only its inputs: understand the question, recall related problems, examine the answer,
backtrack. Llama3.3-70B went from 13.1 to 29.8 on AIME; 7–8B models gained little. `improve`'s
recall, propose, examine and backtrack states follow that split. [CogER](https://arxiv.org/abs/2512.15089)
uses four levels (no thinking, thinking, extended, delegate) and says "when uncertain, choose the
higher level", which is the ladder above. [MeCo](https://arxiv.org/abs/2502.12961) is on a model
knowing when it needs a tool. None of these was tried here. The evidence is thin for this use: the gains in the first paper are on maths problems, and nothing shows they carry to software work or to writing. They are a source of names for states, not a reason to expect a result.

## How this sits with thread-flow's words

In the words of `2026-11-30-exchange.md`: a kind of unfitted request is fiber; a weave draft is a
candidate; the gate gives evidence; adoption is canonizing. The owner's "no" is a signal, not a
failure, and `improve`'s `rejecting` keeps it. One difference: `2026-11-30-issue-workflow.md` has
an owner-accept step. The owner has since said approval is not the flow for weaves, so that step
does not carry over to them.

## DeepSeek, as read on 2026-12-12

From the [pricing page](https://api-docs.deepseek.com/quick_start/pricing) and the [cache
guide](https://api-docs.deepseek.com/guides/kv_cache). The price table lost its columns when
fetched; which column is which model is inferred from their order.

| model id | input, cache hit | input, miss | output |
|---|---|---|---|
| `deepseek-flash` | $0.003 | $0.15 | $0.60 |
| `deepseek-v4-pro` | $0.022 | $0.66 | $1.98 |

USD per million tokens, off-peak. Peak (01:00–04:00 and 06:00–10:00 UTC, weekdays) is double. Both
have a 1M context. Thinking is on by default on both and must be turned off for deciders. Caching
is automatic, by prefix, best effort. Those pages show no batch API and no free tier.

## Questions for the owner

1. Which kind of text does `write` take first: an answer to a pointed question, a brief, a doc?
2. Which outputs count as "let stand": every one the owner opened, or only ones replied to?
3. How many repairs before pro is asked: two, as sketched, or none for a first run?

## What this note does not settle

- the file format of the gate, and where it is kept
- how good outputs are damaged for each kind of criterion; a program can do word and source
  damage, and what damages a decider criterion is open
- how a criterion is retired
- how like weaves are recognised, and so how far a kept branch applies
- the shape of the join and the SHA-on-every-event asks of stol
- whether any of the five weaves becomes a spec; they are sketches

## Appendix: the weaves

### `write.stol.json`

```json
{
  "weavecode": 0.1,
  "says": {
    "passed":  ["kind", "gate_sha", "repairs", "raised", "usage"],
    "stuck":   ["kind", "gate_sha", "faults"],
    "faulted": ["kind", "gate_sha", "rung", "criteria"]
  },
  "start": "gathering",
  "state": {
    "gathering": {
      "take": "gather",
      "move": [{ "completed": "drafting" }, { "failed": "broken" }]
    },
    "drafting": {
      "take": "draft",
      "move": [
        { "completed": "waiting-drafting", "when": { "eq": ["result", "waiting"] } },
        { "completed": "shape" },
        { "failed": "broken" }
      ]
    },
    "waiting-drafting": { "move": [{ "after": "1h", "go": "drafting" }] },

    "shape": {
      "take": "shape",
      "move": [
        { "completed": "faulted", "when": { "gt": ["faults", 0] }, "say": "faulted" },
        { "completed": "words" },
        { "failed": "broken" }
      ]
    },
    "words": {
      "take": "words",
      "move": [
        { "completed": "faulted", "when": { "gt": ["faults", 0] }, "say": "faulted" },
        { "completed": "grounding" },
        { "failed": "broken" }
      ]
    },
    "grounding": {
      "take": "ground",
      "move": [
        { "completed": "faulted", "when": { "gt": ["faults", 0] }, "say": "faulted" },
        { "completed": "judging" },
        { "failed": "broken" }
      ]
    },
    "judging": {
      "take": "judge",
      "move": [
        { "completed": "waiting-judging", "when": { "eq": ["result", "waiting"] } },
        { "completed": "faulted", "when": { "gt": ["faults", 0] }, "say": "faulted" },
        { "completed": "keeping" },
        { "failed": "broken" }
      ]
    },
    "waiting-judging": { "move": [{ "after": "1h", "go": "judging" }] },

    "faulted": {
      "move": [
        { "when": { "lt": ["repairs", 2] }, "go": "repairing" },
        { "when": { "ne": ["raised", true] }, "go": "raising" },
        { "otherwise": "stuck", "say": "stuck" }
      ]
    },
    "repairing": {
      "take": "repair",
      "move": [
        { "completed": "waiting-repairing", "when": { "eq": ["result", "waiting"] } },
        { "completed": "shape" },
        { "failed": "broken" }
      ]
    },
    "waiting-repairing": { "move": [{ "after": "1h", "go": "repairing" }] },
    "raising": {
      "take": "raise",
      "move": [
        { "completed": "waiting-raising", "when": { "eq": ["result", "waiting"] } },
        { "completed": "shape" },
        { "failed": "broken" }
      ]
    },
    "waiting-raising": { "move": [{ "after": "1h", "go": "raising" }] },

    "keeping": {
      "run": "keep",
      "move": [{ "completed": "out", "say": "passed" }, { "failed": "out" }]
    },
    "out":   { "move": [{ "when": { "eq": ["commented", true] }, "go": "handing" }] },
    "stuck": { "move": [{ "when": { "eq": ["commented", true] }, "go": "handing" }] },
    "handing": {
      "run": "hand",
      "move": [{ "completed": "noted" }, { "failed": "unsent" }]
    },
    "noted": {}, "broken": {}, "unsent": {}
  }
}
```

### `gate.stol.json`

```json
{
  "weavecode": 0.1,
  "says": {
    "admitted":       ["criterion", "judged_by", "gate_sha", "tries", "caught"],
    "not-understood": ["understood"],
    "unproven":       ["criterion", "misses", "false_alarms", "caught"],
    "swept":          ["gate_sha", "holes"]
  },
  "start": "reading",
  "state": {
    "reading": {
      "take": "read",
      "move": [
        { "completed": "waiting-reading", "when": { "eq": ["result", "waiting"] } },
        { "completed": "not-understood", "when": { "eq": ["result", "unclear"] }, "say": "not-understood" },
        { "completed": "writing" },
        { "failed": "broken" }
      ]
    },
    "waiting-reading": { "move": [{ "after": "1h", "go": "reading" }] },
    "writing": {
      "take": "write",
      "move": [
        { "completed": "waiting-writing", "when": { "eq": ["result", "waiting"] } },
        { "completed": "proving" },
        { "failed": "broken" }
      ]
    },
    "waiting-writing": { "move": [{ "after": "1h", "go": "writing" }] },
    "proving": {
      "take": "prove",
      "move": [
        { "completed": "breaking", "when": { "all": [{ "eq": ["misses", 0] }, { "eq": ["false_alarms", 0] }] } },
        { "completed": "unproven", "when": { "ge": ["tries", 3] }, "say": "unproven" },
        { "completed": "writing" },
        { "failed": "broken" }
      ]
    },
    "breaking": {
      "take": "break",
      "move": [
        { "completed": "admitting", "when": { "eq": ["slipped", 0] } },
        { "completed": "unproven", "when": { "ge": ["tries", 3] }, "say": "unproven" },
        { "completed": "writing" },
        { "failed": "broken" }
      ]
    },
    "admitting": {
      "run": "admit",
      "move": [{ "completed": "admitted", "say": "admitted" }, { "failed": "unkept" }]
    },

    "sweeping": {
      "take": "sweep",
      "move": [{ "completed": "swept", "say": "swept" }, { "failed": "broken" }]
    },

    "not-understood": { "move": [{ "when": { "eq": ["commented", true] }, "go": "reading" }] },
    "unproven":       { "move": [{ "when": { "eq": ["commented", true] }, "go": "reading" }] },
    "admitted": {}, "swept": {}, "broken": {}, "unkept": {}
  }
}
```

### `door.stol.json`

```json
{
  "weavecode": 0.1,
  "says": { "handed": ["kind", "weave"], "unfitted": ["kind", "usage"] },
  "start": "routing",
  "state": {
    "routing": {
      "take": "route",
      "move": [
        { "completed": "handing", "when": { "eq": ["match", "fits"] } },
        { "completed": "solving" },
        { "failed": "broken" }
      ]
    },
    "handing": {
      "run": "hand",
      "move": [{ "completed": "handed", "say": "handed" }, { "failed": "unsent" }]
    },
    "solving": {
      "take": "solve",
      "move": [
        { "completed": "waiting-solving", "when": { "eq": ["result", "waiting"] } },
        { "completed": "counting", "say": "unfitted" },
        { "failed": "broken" }
      ]
    },
    "waiting-solving": { "move": [{ "after": "1h", "go": "solving" }] },
    "counting": {
      "query": "seen",
      "move": [
        { "completed": "offering", "when": { "ge": [{ "query": "count" }, 3] } },
        { "completed": "answered" },
        { "failed": "answered" }
      ]
    },
    "offering": {
      "run": "offer",
      "move": [{ "completed": "offered" }, { "failed": "answered" }]
    },
    "handed": {}, "answered": {}, "offered": {}, "broken": {}, "unsent": {}
  }
}
```

### `make.stol.json`

```json
{
  "weavecode": 0.1,
  "says": { "made": ["kind", "weave", "usage"], "fitted": ["kind", "weave"], "stuck": ["kind", "gate_faults"] },
  "start": "gathering",
  "state": {
    "gathering": {
      "take": "gather",
      "move": [{ "completed": "matching" }, { "failed": "broken" }]
    },
    "matching": {
      "take": "match",
      "move": [
        { "completed": "fitted", "when": { "eq": ["match", "fits"] }, "say": "fitted" },
        { "completed": "framing" },
        { "failed": "broken" }
      ]
    },
    "framing": {
      "take": "frame",
      "move": [{ "completed": "drafting" }, { "failed": "broken" }]
    },
    "drafting": {
      "take": "draft",
      "move": [
        { "completed": "waiting-drafting", "when": { "eq": ["result", "waiting"] } },
        { "completed": "checking" },
        { "failed": "broken" }
      ]
    },
    "waiting-drafting": { "move": [{ "after": "1h", "go": "drafting" }] },
    "checking": {
      "take": "check",
      "move": [
        { "completed": "trying", "when": { "eq": ["faults", 0] } },
        { "completed": "stuck", "when": { "ge": ["mends", 3] }, "say": "stuck" },
        { "completed": "mending" },
        { "failed": "broken" }
      ]
    },
    "mending": {
      "take": "mend",
      "move": [{ "completed": "checking" }, { "failed": "broken" }]
    },
    "trying": {
      "take": "try",
      "move": [
        { "completed": "waiting-trying", "when": { "eq": ["result", "waiting"] } },
        { "completed": "gating" },
        { "failed": "broken" }
      ]
    },
    "waiting-trying": { "move": [{ "after": "1h", "go": "trying" }] },
    "gating": {
      "take": "gate",
      "move": [
        { "completed": "keeping", "when": { "eq": ["gate_faults", 0] } },
        { "completed": "stuck", "when": { "ge": ["mends", 3] }, "say": "stuck" },
        { "completed": "mending" },
        { "failed": "broken" }
      ]
    },
    "keeping": {
      "run": "keep",
      "move": [{ "completed": "kept", "say": "made" }, { "failed": "unkept" }]
    },
    "kept":  { "move": [{ "when": { "eq": ["refine", true] }, "go": "refining" }] },
    "stuck": { "move": [{ "when": { "eq": ["refine", true] }, "go": "refining" }] },
    "refining": {
      "take": "refine",
      "move": [{ "completed": "drafting" }, { "failed": "broken" }]
    },
    "fitted": {}, "broken": {}, "unkept": {}
  }
}
```

### `improve.stol.json`

```json
{
  "weavecode": 0.1,
  "says": {
    "trace":    ["weave", "weave_sha", "kind", "parent"],
    "adopted":  ["weave", "weave_sha", "rule", "target", "cost_ratio", "pass_change", "asks_change"],
    "rejected": ["weave", "weave_sha", "rule", "target", "reason"],
    "reverted": ["weave", "weave_sha", "reason"]
  },
  "start": "observing",
  "state": {
    "observing": {
      "take": "observe",
      "move": [
        { "completed": "nothing-to-do", "when": { "eq": ["finding", "none"] } },
        { "completed": "recalling" },
        { "failed": "broken" }
      ]
    },
    "recalling": {
      "take": "recall",
      "move": [
        { "completed": "rejected", "when": { "eq": ["tried", true] } },
        { "completed": "proposing" },
        { "failed": "broken" }
      ]
    },
    "proposing": {
      "take": "propose",
      "move": [
        { "completed": "waiting-proposing", "when": { "eq": ["result", "waiting"] } },
        { "completed": "checking" },
        { "failed": "broken" }
      ]
    },
    "waiting-proposing": { "move": [{ "after": "1h", "go": "proposing" }] },
    "checking": {
      "take": "check",
      "move": [
        { "completed": "rejecting", "when": { "eq": ["touches_gate", true] } },
        { "completed": "replaying", "when": { "eq": ["faults", 0] } },
        { "completed": "rejecting", "when": { "ge": ["tries", 2] } },
        { "completed": "backtracking" },
        { "failed": "broken" }
      ]
    },
    "backtracking": {
      "take": "backtrack",
      "move": [{ "completed": "proposing" }, { "failed": "broken" }]
    },
    "replaying": {
      "take": "replay",
      "move": [
        { "completed": "waiting-replaying", "when": { "eq": ["result", "waiting"] } },
        { "completed": "examining" },
        { "failed": "broken" }
      ]
    },
    "waiting-replaying": { "move": [{ "after": "1h", "go": "replaying" }] },
    "examining": {
      "move": [
        { "when": { "any": [{ "lt": ["pass_change", 0] }, { "gt": ["asks_change", 0] }, { "ge": ["cost_ratio", 1] }] }, "go": "rejecting" },
        { "otherwise": "adopting" }
      ]
    },
    "adopting": {
      "run": "adopt",
      "move": [{ "completed": "watching", "say": "adopted" }, { "failed": "unkept" }]
    },
    "watching": {
      "query": "live",
      "move": [
        { "completed": "reverting", "when": { "eq": [{ "query": "worse" }, true] } },
        { "completed": "settled",   "when": { "eq": [{ "query": "enough" }, true] } },
        { "completed": "resting" },
        { "failed": "resting" }
      ]
    },
    "resting": { "move": [{ "after": "1h", "go": "watching" }] },
    "reverting": {
      "run": "revert",
      "move": [{ "completed": "rejecting", "say": "reverted" }, { "failed": "unkept" }]
    },
    "rejecting": {
      "run": "remember",
      "move": [{ "completed": "rejected", "say": "rejected" }, { "failed": "unkept" }]
    },
    "settled": {}, "rejected": {}, "nothing-to-do": {}, "broken": {}, "unkept": {}
  }
}
```

