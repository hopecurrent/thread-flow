# Bootstrap: a weave-powered harness that builds itself

**Status:** plan, draft. A list of issues, what each needs, and which can be built side by side.
It is not a spec. Nothing in it is built beyond what "What exists" says, and no real model has
been asked by any of it.

**Date:** 2026-12-13

**Companions:** `2026-12-13-angles.md` (the front), `2026-11-30-issue-workflow.md` and
`2026-11-30-exchange.md` (issues, threads, the gate), `2026-12-12-duplication-and-divergence.md`,
`workers/sift/README.md`, `workers/weave-code/README.md`.

## The aim, and the constraint

The owner types in a shell. What is said is distilled, through weaves, into actions; an action
that is work becomes an issue; an issue is built by a weave with a cheap model and judged by the
repository's own check. The harness is itself such a repository, so it builds its own next issue.

The constraint: a large model, Opus, is at hand for a limited time only.
So the plan answers one question first: **what must Opus build, so that everything after it can
be built by the harness with flash?**

## How the cost is kept down

1. **Opus builds the loop and the gate, and little else.** The loop is: issue in, change out,
   judged by `./check`. The gate is tests. Everything the loop can build, it builds.
2. **Opus writes tests for work it does not build.** A failing test and a short issue is a work
   item flash can finish and a program can judge. Tests are the durable form of Opus's time. So
   for every later issue, Opus writes the test and the issue now, and leaves the code.
3. **The premise is tried early and cheaply.** Whether flash can make a passing change from one
   plan and one edit is not known. Issue 8 finds out, for cents, before much rests on it. If it
   cannot, the remaining Opus time goes to building directly, and the loop takes smaller issues.
4. **At run time, the ladder:** a program, then a decider, then flash, then a larger model for a
   plan only. An answer is never paid for twice. A kept fact means no call at all.
5. **After that time, the larger model is `deepseek-v4-pro`** through the same adapter,
   asked for plans only. It is a setting, not a change.
6. **Shell first.** `sh`, `jq`, `curl`, `git`, and a stol built from its checkout. thread-flow's
   Rust ledger and dispatcher are joined later, by an issue, when the shell version has shown
   what it needs.

## What exists

| what | where | state |
|---|---|---|
| stol: runs a weave, holds records | `stol-worker-requests/target/debug/stol` | built, 2026-12-12 |
| the model adapter: answer store, cost rows, cap, settings file, OpenRouter | `workers/sift/adapter`, `settings.example` | tested on a stand-in address; never met a real model |
| marking, fanning, posting records that name a parent, settling against kept decisions, like-record merging, the task at hand, the conflict that becomes a condition | `workers/sift/leaves` | tested on stand-ins, 17 tests |
| the code weave: gather, plan, edit, apply, judge, repair, remember | `workers/weave-code` | tested on stand-ins; written for the older `sto` and weavecode `1`; its model and memory adapters are stand-ins |
| the angles weave | `design/notes/2026-12-12-weaves/angles.stol.json` | passes `stol check`; no command written |

## The issues

Sizes: XS under an hour of a builder, S a few hours. "Builds": who writes the code. Every issue
ends with its tests in `./check`.

### Wave 0: one after the other, first

| # | issue | done when | size | builds |
|---|---|---|---|---|
| 1 | **A home and one check.** The harness gets one folder under git: `sift`'s commands, adapter, settings and tests moved in; `./check` runs every test and both `stol check`s; folders by lane: `lib/`, `adapter/`, `angles/`, `issues/`, `code/`, `grow/`, `bin/`. `lib/` and `adapter/` are frozen after this: a lane changes them only by its own issue. | `./check` passes from a fresh clone, with no model asked | S | Opus |
| 2 | **The first real call.** `sift` is run on five ideas with the owner's key. What breaks against a real model is fixed: the request, the schema, thinking off, the cost in the reply. | five ideas give a report; the cost rows hold real figures; the cap stops a run | XS, plus fixes | Opus; the run is the owner's |

### Wave 1: four lanes side by side, after 1

Each lane owns its folder. No lane edits another's files.

**Lane A, `code/`: the loop that builds.**

| # | issue | done when | size | needs |
|---|---|---|---|---|
| 3 | **The code weave runs on stol.** `weave-code` moved to weavecode `0.1`, with records that carry a key, the loop guards, and the harness's adapter as its model adapter. | its seven paths pass under a real stol on the fixture, stand-in model | S | 1 |
| 4 | **Context from plain tools.** The memory adapter's `context` and `remember`, with no server: for each file an issue touches, its places (a shell function, or the whole of a small file) within the token budget; with no file named, `git grep` for the issue's words. Lessons are kept in a file a touched file. | `gather` gives places with exact lines for the fixture and for this repository's own files; a lesson written is given back for the same file | S | 1 |
| 5 | **A change becomes a commit.** `send change`: the passed diff is committed on a branch named for the issue, in the checkout, and nothing is pushed. `send question`: the questions go back onto the issue's record. | a passed item leaves one commit on its branch; a question reaches the issue | XS | 3 |

**Lane B, `issues/`: issues as records.**

| # | issue | done when | size | needs |
|---|---|---|---|---|
| 6 | **The issue weave.** An issue is a record with the thread's fields: target, base, goal, done-when, verification, touches, non-goals. A program checks the fields and says what is missing; that is the deterministic check of the issue-workflow note. Ready issues wait in `ready`. No state waits for approval. | an issue with every field reaches `ready`; one without is in `returned` with each missing field named; an issue edited after `ready` leaves it | S | 1 |
| 7 | **The queue.** One issue for a target is built at a time, oldest first, or the one that serves the task at hand. It is handed to the code weave, and the issue hears the end: built, asked, or stuck. | two ready issues for one target are built one after the other; each ends in the state the code weave ended in | S | 6, 3 |

**Lane C, `angles/`: the front.**

| # | issue | done when | size | needs |
|---|---|---|---|---|
| 9 | **Asking an angle.** `ask-angle` and `post-findings`: the prompt read from the angle's question and its kept examples, oldest first; findings with spans; a finding whose span is not in the statement is dropped; findings on one span name each other. `settled`. The weave wired with stand-ins after it. | a statement fanned to nine angles gives findings in `grounding`; a made-up span is dropped; overlap is linked | S | 1 |
| 10 | **Grounding.** `check` and `answer` over kept facts, from `sift`'s settling; `match-goal` over the purpose and the task at hand; `resolve` over things; `keep-fact`; `offer`; `reopen`. | each of the six end states is reached by a test finding; a kept fact meets a later like claim with no model asked | S | 9 |
| 11 | **The reply.** A template: Heard, Ground, Gap, Could do, one question. The question is the gap the most findings rest on. No model. | the angles note's example statement, on stand-ins, gives a reply in that shape with one question | XS | 10 |

**Lane D, `bin/`: the shell.**

| # | issue | done when | size | needs |
|---|---|---|---|---|
| 12 | **`spin`.** One command. With no argument it is a prompt: a line in, a reply out, in seconds. It starts the stols it needs and stops them. `spin answer`, `spin issues`, `spin cost`. It reads the settings file. The name is the exchange note's verb; the owner may change it. | a line typed gives a reply on stand-ins; closing it leaves no process behind; `spin cost` shows the day's spend | S | 1; its real use, 11 |

### Wave 2: where the lanes meet

| # | issue | done when | size | needs | builds |
|---|---|---|---|---|---|
| 8 | **The premise: one real change by flash.** A made-up issue on the fixture, then one small real issue on this repository, each through the issue weave and the code weave with the real adapter. What fails is fixed, or written down as what flash cannot do. | a real issue ends as a commit that passes `./check`, built by flash, with its cost written; or a plain account of where it failed | S | 2, 4, 5, 7 | Opus; the run is the owner's |
| 13 | **An offer becomes an issue.** An offered action, with the findings on its span, is drafted as an issue by a program; each thread field it lacks is a gap, and the reply's question asks for it. When no field is missing it is posted to the issue weave. | a statement that wants something built ends, after its gaps are answered, as an issue in `ready` | S | 6, 11 | Opus |
| 14 | **Things and facts from the repository.** A program, no model: file names, weave and state names, command names as things; the lines of `README` and `AGENTS.md` as facts with their source. Run again when the commit moves. | a reference to a real state or file resolves with no one asked | XS | 10 | the loop, as its first issue after 8 |

### Wave 3: written by Opus now as a test and an issue, built by the loop

For each, Opus writes the failing test and the issue while it is at hand, and builds
none of it. They are the loop's first real work, in this order.

| # | issue | needs |
|---|---|---|
| 15 | `copy`, `keep` and `withdraw` on a weave file and a state's examples; a met finding is kept as an example of its angle | 9 |
| 16 | the four counts for each state from the events file: asked, found, kept, corrected | 9 |
| 17 | five uncaught findings alike make a new angle, alongside | 15, 16 |
| 18 | an angle that finds nothing kept in fifty askings is asked of one statement in ten | 16 |
| 19 | the owner's correction of a finding is kept as a "not this" example | 15 |
| 20 | the conflict that becomes a condition, moved from `sift` to facts | 10 |
| 21 | a plan by the larger model when flash's change fails twice; the model is a setting | 8 |
| 22 | a finished issue's events are turned into statements: a failed state is a claim, a repair is a lesson | 8, 9 |
| 23 | the reply's wording by one model call, kept only if the owner's corrections fall | 11 |
| 24 | thread-flow's ledger holds the issues, in place of the issue weave's own file | 7 |

## The order, and what runs side by side

```text
1 ──┬── 2 ───────────────────────────────┐
    ├── A: 3 ── 5 ──┐                    │
    │      4 ───────┤                    │
    ├── B: 6 ── 7 ──┴── 8 (the premise) ─┴── 14, then wave 3 by the loop
    ├── C: 9 ── 10 ── 11 ──┬── 13
    └── D: 12 ─────────────┘
    wave 3's tests and issues: written by Opus at any time after 1
```

Up to four builders at once after issue 1: one a lane. Each works in its own worktree and its own
folder, and merges only with `./check` passing.

## If the Opus time runs short

In this order, stopping where it must:

1. Issues 1 and 2.
2. Lanes A and B, then 8. After 8 the harness can build.
3. Wave 3's tests and issues, 15 to 24, with no code. This is what lets flash carry on alone.
4. Lane C and 12, by Opus if time remains; if not, they are the loop's work, and their tests are
   written first under 3.

## What may go wrong

- **Flash may not build from one plan and one edit.** Issue 8 says so early. The ways out, in
  order: smaller issues, the larger model for the plan, more repairs, and Opus building directly
  while it lasts.
- **A loop that builds itself can break itself.** `./check` is the gate, it runs on a branch, and
  nothing is merged that fails it. The tests are the one thing the loop does not edit without the
  owner: an issue that changes a test says so in its title.
- **Shell reaches its limit.** Commands that fetch every record and filter are slow with many
  records. That is when issue 24 is worth its cost.
- **One real call has never been made.** Issue 2 is second for that reason.

## Questions for the owner

1. Where does the harness live: a folder in thread-flow, or a repository of its own beside it?
2. Is `spin` the command's name?
3. May the loop commit to a branch by itself, with the merge left to the owner, or should a
   passing branch be merged by itself too?

## What this plan does not settle

- how a branch built by the loop is merged, and by whom
- whether issues are also mirrored to GitHub
- the numbers carried from the angles note
- when the Rust parts of thread-flow take over from the shell
