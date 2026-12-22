# Moving the weaves out of the app

Date: 2026-12-22

Follows decision 0037, and the conformance audit of the same date (pull request #138). The audit
found this app standing behind five decisions, and this note takes the first of them: a weave
lives in its own repository, and this app holds no weave of its own.

The audit's other findings belong to the tree's own note: the core's notion of a tree, the
domain's, the specs that describe the tree process, the adapter with four names, the six resource
kinds, the purge-list words, and the seams for them. This note moves the weaves out, and nothing
else.

## What stands in the way

- `crates/server/src/design_loop.rs` compiles the design loop into the app: 33 `include_str!`
  calls over its document and every leaf.
- 14 files under `crates/` name `weaves/`.
- `weaves/design-loop`, `weaves/walk-through`, and `targets/first-page` sit in this tree.
- `specs/11-weaves.md` describes a weave's body, its settings, and its token, which is stol's
  document format living inside this app.
- The app's tests need a weave in the tree before they run at all.

## The tasks

A task is one change, one sitting, one reviewable diff. Each task names what changes, the files it
touches, what it depends on, what holds it afterwards, and its size. The tasks sit in lanes. A lane
is a set of tasks that can run at once without touching the same file, and the person runs one
agent per lane in its own worktree. Two tasks that touch one file sit in different lanes, and the
order below says which goes first. Seven tasks start at once. They are A1, B1, B2, B4, C3, E1, and
E2.

### Lane A, the app reads a weave at run time (w1)

**A1. The app reads the design-loop weave from its home, not the build.** `const FILES` at
`crates/server/src/design_loop.rs:49-182` becomes the weave's files by relative path, and `lay_out`
at `:198-215` reads each from the weave's home and writes it under `DATA/weaves/design-loop`. The
app already reads a weave's file through the files port (`crates/service/src/weaves.rs:54-64`).
**A weave has no set home**: a person opens one the way they open a document, by naming a path, or
points at one like a URL, so the app takes a place rather than a folder it keeps. Files: `crates/server/src/design_loop.rs`,
`crates/server/src/registry.rs:199-203`, `crates/server/src/run.rs:588-589`. Starts at once. R1
holds it. Size M.

**A2. The R1 check.** A new test reads the workspace's source for `weaves/` and for a weave
compiled in with `include_str!`, in the style of `crates/system/tests/one_part.rs`. File: a new
`crates/xtask/tests/weaves.rs`. Depends on A1. The check holds it. Size S.

### Lane B, the app's tests stop needing a weave in the tree (w3)

**B1. The walk tests build a fixture.** `weave_folder` at `crates/walk/tests/common/mod.rs:299-305`
reads `weaves/walk-through`, and `crates/walk/tests/weave.rs:204` names the same folder in a
message. Each builds a fixture weave in a temporary folder with `stol new` instead. Files:
`crates/walk/tests/common/mod.rs`, `crates/walk/tests/weave.rs`. Starts at once. The fixture test
holds it. Size S.

**B2. The card-maker test builds a fixture.** `add_weave_is_checked_by_the_kept_stol` at
`crates/server/tests/card_maker_tools.rs:566-587` reads `weaves/walk-through`; it builds a fixture
with `stol new` instead. File: `crates/server/tests/card_maker_tools.rs`. Starts at once. The test
holds it. Size S.

**B3. The registry test stops asserting the laid-out file.**
`weave_builtin_the_hub_start_registers_the_design_loop_weave` at
`crates/server/tests/registry.rs:434-498` asserts the file under `data`; it asserts the body
alone. File: `crates/server/tests/registry.rs`. Depends on A1. The test holds it. Size S.

**B4. The fixtures stop naming the tree.** The fixture paths at
`crates/service/tests/permissions.rs:922-926`, `crates/service/tests/weave_list.rs:232-233`,
`crates/service/tests/weave_runs.rs:52-575`, `crates/server/tests/threading.rs:46-232`, and
`crates/server/tests/supervisor.rs:857-867` name `weaves/` as a relative path under a scratch
folder; each names a folder that is not the tree. Files: those five. Starts at once. R1 holds it.
Size S.

### Lane C, the weaves leave the tree (w2, w4, w5)

**C1. The design loop leaves.** `weaves/design-loop/**` goes, and the app points at the weave's own
repository. Files: `weaves/design-loop/**` (deleted), `crates/server/src/run.rs` (the home),
`specs/11-weaves.md:126-136` (`WEAVE-builtin`). Depends on A1. R1 holds it. Size M.

**C2. The walk-through leaves.** `weaves/walk-through/**` goes, beside the design loop. Files:
`weaves/walk-through/**` (deleted), `crates/walk/Cargo.toml:1-2`, `crates/walk/src/lib.rs:2`,
`AGENTS.md:35`. Depends on B1. R1 holds it. Size S.

**C3. The first target leaves.** `targets/first-page/**` goes to a repository of its own. File:
`targets/first-page/**` (deleted). Starts at once. R1 holds it. Size XS.

### Lane D, the specs stop describing stol's format (w6)

**D1. The spec's weave-format lines become questions.** Each line of `specs/11-weaves.md:74-136`
that states a weave's body, its settings, or its token becomes a question: does the app need this
to hand work over, or can the weave say it? File: `specs/11-weaves.md`. Depends on C1. R2 holds
it. Size M.

**D2. The R2 check.** A new test reads `specs/` for `WEAVE-runs`, `WEAVE-env`, and `WEAVE-token` in
the app's own words. File: a new `crates/xtask/tests/weave_words.rs`. Depends on D1. The check
holds it. Size S.

### Lane E, the boundaries that wait for nothing (r4, r5)

**E1. The R4 check.** A new test reads `crates/domain/` for an IO crate, so the domain's no-IO
boundary fails a build rather than resting on the crate graph alone. File: a new
`crates/xtask/tests/domain_io.rs`. Starts at once. The check holds it. Size XS.

**E2. R5 in `AGENTS.md`.** The rule that a decision's header carries its fields without colons
joins the rules about decisions. File: `AGENTS.md`. Starts at once. The rule holds it. Size XS.

### Lane F, a character receives the weave's document (w7)

**F1. The character gets the weave's words unparsed.** The app finds a weave, hands its words to
the character, and parses nothing, so a weave written to a newer format stays readable and a format
the app cannot read stays visible. Files: `crates/service/src/weaves.rs:28-64`,
`crates/service/src/weave_reading.rs`. Depends on A1. A test holds it. Size S.

## The collision surface

Three files sit in more than one task. Each pair sits in two lanes, and the order below says which
goes first.

- `crates/server/src/run.rs` sits in A1 (Lane A) and C1 (Lane C). A1 goes first: it puts the home
  in the composition root, and C1 then points that home at the weave's repository.
- `specs/11-weaves.md` sits in C1 (Lane C) and D1 (Lane D). C1 goes first: it removes the builtin's
  line, and D1 then rewrites the format lines that remain.
- `AGENTS.md` sits in C2 (Lane C) and E2 (Lane E). E2 goes first: it adds a rule, and C2 then
  edits the walk-through's row.

## The rules

A boundary holds only when something holds it. Today exactly one boundary in this app has a
check, `no_source_outside_the_part_names_a_system` in `crates/system/tests/one_part.rs`, and it
caught a shortcut across that boundary on the day it mattered. One boundary has the crate graph
and no check, `the domain has no IO`. Five boundaries have nothing, which is how five decisions
drifted in two days.

Each rule below is a test that reads the tree, in the style of `one_part.rs`. It lands with the
task that needs it, so a rule arrives before the drift it prevents.

- **R1.** Nothing under `crates/` or `app/` names `weaves/`, and no source compiles a weave in
  with `include_str!`. Lands with A1.
- **R2.** `specs/` does not state a weave's document format: no `WEAVE-runs`, `WEAVE-env`, or
  `WEAVE-token` in this app's own words. Lands with D1.
- **R3.** The purge list in `design/glossary.md` holds, so none of its words appears as a concept
  in the app's code or its specs. Lands with the purge work.
- **R4.** The domain has no IO, held by a check rather than by the crate graph alone. Size XS,
  and it can land at any time.
- **R5.** A decision's header carries its fields without colons, since a colon after a field name
  fails the org's prose check both ways: `Google.Colons` demands a lowercase word after it and
  `Voices.ColonReveal` refuses one. This one belongs in `AGENTS.md`, where the rules about
  decisions already live, rather than in a test.
- **R6.** The repository's root holds only the Markdown that belongs there: `README.md`,
  `AGENTS.md`, `USING.md`, `CODE_OF_CONDUCT.md`, `TESTING.md`, and `LANES.md`. A working record
  belongs in `design/notes/`, not at the root. Held by `crates/xtask/tests/root.rs`.

## Order

1. **A1**, the enabling change, with **R1**.
2. **B1** to **B4**, the proof that the app can run a weave it holds no copy of.
3. **C1** to **C3**, the move itself, now that the app can point elsewhere.
4. **D1**, so the words follow the code, with **R2**.
5. **F1** whenever the app must run a weave it did not write, which is the same moment the design
   loop stops being the only weave it knows.

**E1** and **E2** wait for nothing and can land first.
