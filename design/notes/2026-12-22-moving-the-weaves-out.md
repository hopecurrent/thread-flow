# Moving the weaves out of the app

Date: 2026-12-22

Follows decision 0037, and the conformance audit of the same date (pull request #138). The audit
found this app standing behind five decisions, and this note takes the first of them: a weave
lives in its own repository, and this app holds no weave of its own.

The design has moved since this plan was written. The design note of 2026-12-23 and ADRs 0039 and
0040 add candidate/canon, three stores, and a translation layer. None of these changes the
mechanical work of moving weaves out of the app's tree. Two things to note: Lane D turns
weave-format lines into questions, and the output contract stol must extend (settled question 2 in
the design note) may shape the answers; and the three-part storage split means the store for weave
records may change shape, but this plan only removes weaves from the tree, not from the store. The
plan's tasks, lanes, and batches are still correct.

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

## How this cut splits the work

The first cut gave each task a theme, and a task that spans four files takes one agent a long
sitting and collides with every task that names one of its files. This cut gives each task one
file, or one file and its own test, so a task is one sitting and one reviewable diff. A task that
touched N files became N tasks, except where two files must move together to compile: those stay
one task, and this note names the pair below. A task keeps only the dependencies that are real (the
code does not compile, or a check cannot pass, until the other lands), and this cut drops the rest,
with the reason. The tasks sit in lanes, and a lane holds tasks that can run at once without
touching one file. The batches at the end group the tasks into pull requests whose files are
disjoint, so one CI cycle carries many tasks.

## The tasks

A task is one file, or one file and its own test, one sitting, one reviewable diff. Each task names
its file, its change in one line, what it depends on, what holds it afterwards, and its size. Where
a task changed, this note quotes the plan's own words.

### Lane A, the app reads a weave at run time (w1)

**A1a. The app reads the design-loop weave from its home, not the build.** `const FILES` at
`crates/server/src/design_loop.rs:49-182` becomes the weave's files by relative path, and `lay_out`
at `:198-215` reads each from the weave's home and writes it under `DATA/weaves/design-loop`. The
plan's A1 said "a weave has no set home: a person opens one the way they open a document, by naming
a path," so the app takes a place rather than a folder it keeps. File:
`crates/server/src/design_loop.rs`. Starts at once. Held by A2. Size S.

**A1b. The registry passes the weave's home.** `ship_design_loop` at
`crates/server/src/registry.rs:199-203` hands `lay_out` the home. File:
`crates/server/src/registry.rs`. Depends on A1a, because the code does not compile until `lay_out`
takes the home. Held by A2. Size XS.

**A1c. The composition root passes the home.** The call at `crates/server/src/run.rs:588-589`.
File: `crates/server/src/run.rs`. Depends on A1b, because the code does not compile until
`ship_design_loop` takes the home. Held by A2. Size XS.

**A2. The R1 check.** A new test reads the workspace's source for `weaves/` and for a weave
compiled in with `include_str!`, in the style of `crates/system/tests/one_part.rs`. File: a new
`crates/xtask/tests/weaves.rs`. Depends on A1a, because the check cannot pass until the app reads a
weave at run time. The check holds it. Size S.

### Lane B, the app's tests stop needing a weave in the tree (w3)

**B1a. The walk tests build a fixture.** `weave_folder` at `crates/walk/tests/common/mod.rs:299-305`
reads `weaves/walk-through`; it builds a fixture weave in a temporary folder with `stol new`
instead. File: `crates/walk/tests/common/mod.rs`. Starts at once. Held by B1b. Size XS.

**B1b. The walk test's message stops naming the tree.** `crates/walk/tests/weave.rs:204` names the
same folder in a message; it names the fixture instead. File: `crates/walk/tests/weave.rs`. Depends
on B1a, because the message names what the fixture builds. Held by the fixture test. Size XS.

**B2. The card-maker test builds a fixture.** `add_weave_is_checked_by_the_kept_stol` at
`crates/server/tests/card_maker_tools.rs:566-587` reads `weaves/walk-through`; it builds a fixture
with `stol new` instead. File: `crates/server/tests/card_maker_tools.rs`. Starts at once. Held by
the test. Size S.

**B3. The registry test stops asserting the laid-out file.**
`weave_builtin_the_hub_start_registers_the_design_loop_weave` at
`crates/server/tests/registry.rs:434-498` asserts the file under `data`; it asserts the body alone.
File: `crates/server/tests/registry.rs`. Depends on A1a, because the check cannot pass until the
file sits at the weave's home. Held by the test. Size S.

**B4a. The permissions fixture stops naming the tree.** The fixture path at
`crates/service/tests/permissions.rs:922-926` names `weaves/` as a relative path under a scratch
folder. File: `crates/service/tests/permissions.rs`. Starts at once. Held by A2's check. Size XS.

**B4b. The weave-list fixture stops naming the tree.** `crates/service/tests/weave_list.rs:232-233`.
File: `crates/service/tests/weave_list.rs`. Starts at once. Held by A2's check. Size XS.

**B4c. The weave-runs fixture stops naming the tree.** `crates/service/tests/weave_runs.rs:52-575`.
File: `crates/service/tests/weave_runs.rs`. Starts at once. Held by A2's check. Size XS.

**B4d. The threading fixture stops naming the tree.** `crates/server/tests/threading.rs:46-232`.
File: `crates/server/tests/threading.rs`. Starts at once. Held by A2's check. Size XS.

**B4e. The supervisor fixture stops naming the tree.** `crates/server/tests/supervisor.rs:857-867`.
File: `crates/server/tests/supervisor.rs`. Starts at once. Held by A2's check. Size XS.

### Lane C, the weaves leave the tree (w2, w4, w5)

**C1a. The design loop leaves.** `weaves/design-loop/**` goes, and the app points at the weave's
own repository. File: `weaves/design-loop/**` (deleted). Depends on A1a, because the app must read
the weave from its home first. Held by A2's check. Size XS.

**C1b. The home points at the weave's repository.** The home at `crates/server/src/run.rs:588-589`
now names the design loop's own repository. File: `crates/server/src/run.rs`. Depends on A1c,
because the code does not compile until the home is a parameter. Held by A2's check. Size XS. This
file also carries A1c, so the two tasks sit in different batches.

**C2a. The walk-through leaves.** `weaves/walk-through/**` goes, beside the design loop. File:
`weaves/walk-through/**` (deleted). Depends on B1a, because the walk tests must build their own
fixture first. Held by A2's check. Size XS.

**C2b. The walk crate's header stops naming the tree.** `crates/walk/Cargo.toml:1-2`. File:
`crates/walk/Cargo.toml`. Depends on C2a, because the comment names the folder that goes. Held by
A2's check. Size XS.

**C2c. The walk crate's doc stops naming the tree.** `crates/walk/src/lib.rs:2`. File:
`crates/walk/src/lib.rs`. Depends on C2a. Held by A2's check. Size XS.

**C3. The first target leaves.** `targets/first-page/**` goes to a repository of its own. File:
`targets/first-page/**` (deleted). Starts at once. Held by A2's check. Size XS.

### Lane D, the specs stop describing stol's format (w6)

**D1. The spec's weave-format lines become questions.** Each line of `specs/11-weaves.md:74-136`
that states a weave's body, its settings, or its token becomes a question: does the app need this
to hand work over, or can the weave say it? The `WEAVE-builtin` line at `:126-136` goes. File:
`specs/11-weaves.md`. Depends on A1a. Held by D2's check. Size S. This task absorbs the third file
of the plan's C1: both edit one file, so they are one task.

**D2. The R2 check.** A new test reads `specs/` for `WEAVE-runs`, `WEAVE-env`, and `WEAVE-token` in
the app's own words. File: a new `crates/xtask/tests/weave_words.rs`. Depends on D1, because the
check cannot pass until the format lines go. The check holds it. Size S.

### Lane E, the boundaries that wait for nothing (r4, r5)

**E1. The R4 check.** A new test reads `crates/domain/` for an IO crate, so the domain's no-IO
boundary fails a build rather than resting on the crate graph alone. File: a new
`crates/xtask/tests/domain_io.rs`. The plan's check already stands as `crates/xtask/tests/domain.rs`
on `main`; this task confirms it still holds the boundary. Starts at once. The check holds it.
Size XS.

**E2. R5 in `AGENTS.md`.** The rule that a decision's header carries its fields without colons joins
the rules about decisions, and the walk-through row at `AGENTS.md:35` stops naming the tree. File:
`AGENTS.md`. Starts at once. The rule holds it. Size XS. This task absorbs the fourth file of the
plan's C2: both edit one file, so they are one task.

### Lane F, a character receives the weave's document (w7)

**F1a. The character gets the weave's words unparsed.** The app finds a weave, hands its words to
the character, and parses nothing, so a weave written to a newer format stays readable and a format
the app cannot read stays visible. `crates/service/src/weaves.rs:28-64`. File:
`crates/service/src/weaves.rs`. Depends on A1a. A test holds it. Size S.

**F1b. The reading stops parsing the document.** `crates/service/src/weave_reading.rs` hands the
words on rather than reading them into states. File: `crates/service/src/weave_reading.rs`. Depends
on A1a. A test holds it. Size S.

## The compile-sets

Two sets of files must move together to compile. Each set is one batch, and the tasks in it are one
file each.

- **The weave's home.** `crates/server/src/design_loop.rs` (A1a) gives `lay_out` the home, and the
  code does not compile until `crates/server/src/registry.rs` (A1b) and `crates/server/src/run.rs`
  (A1c) pass it down.
- **The walk-through's comments.** `crates/walk/Cargo.toml` (C2b) and `crates/walk/src/lib.rs`
  (C2c) name the folder that C2a deletes. The three land in one batch.

## The batches

A batch is one pull request whose files are disjoint, so one CI cycle carries every task in it. No
two tasks in a batch touch one file.

| batch | tasks | files | size |
|---|---|---|---|
| 1 | A1a, A1b, A1c, B1a, B1b, B2, B4a, B4b, B4c, B4d, B4e, C2a, C2b, C2c, C3, E1, E2 | `crates/server/src/design_loop.rs`, `crates/server/src/registry.rs`, `crates/server/src/run.rs`, `crates/walk/tests/common/mod.rs`, `crates/walk/tests/weave.rs`, `crates/server/tests/card_maker_tools.rs`, `crates/service/tests/permissions.rs`, `crates/service/tests/weave_list.rs`, `crates/service/tests/weave_runs.rs`, `crates/server/tests/threading.rs`, `crates/server/tests/supervisor.rs`, `weaves/walk-through/**`, `crates/walk/Cargo.toml`, `crates/walk/src/lib.rs`, `targets/first-page/**`, `crates/xtask/tests/domain_io.rs`, `AGENTS.md` | 17 |
| 2 | A2, B3, C1a, C1b, D1, D2, F1a, F1b | `crates/xtask/tests/weaves.rs`, `crates/server/tests/registry.rs`, `weaves/design-loop/**`, `crates/server/src/run.rs`, `specs/11-weaves.md`, `crates/xtask/tests/weave_words.rs`, `crates/service/src/weaves.rs`, `crates/service/src/weave_reading.rs` | 8 |

The plan needed five cycles before, one per step of its order. This cut needs two.

## Tasks that cannot split further

- **A1a** is one file, `crates/server/src/design_loop.rs`, and its `const FILES` and `lay_out` move
  together, so it stays one task.
- **C1a** and **C3** each delete one folder, and a folder is one change, so each stays one task.

## The lanes

- **Lane A** holds A1a, A1b, A1c, and A2, the app reads a weave at run time.
- **Lane B** holds B1a, B1b, B2, B3, and B4a to B4e, the app's tests stop needing a weave.
- **Lane C** holds C1a, C1b, C2a, C2b, C2c, and C3, the weaves leave the tree.
- **Lane D** holds D1 and D2, the specs stop describing stol's format.
- **Lane E** holds E1 and E2, the boundaries that wait for nothing.
- **Lane F** holds F1a and F1b, a character receives the weave's document.

**E1** and **E2** wait for nothing and can land first.

## The collision surface

One file sits in two tasks, and the pair sits in two batches.

- `crates/server/src/run.rs` sits in A1c (batch 1) and C1b (batch 2). A1c goes first: it puts the
  home in the composition root, and C1b then points that home at the weave's repository.

## The rules

A boundary holds only when something holds it. Today exactly one boundary in this app has a
check, `no_source_outside_the_part_names_a_system` in `crates/system/tests/one_part.rs`, and it
caught a shortcut across that boundary on the day it mattered. One boundary has the crate graph
and no check, `the domain has no IO`. Five boundaries have nothing, which is how five decisions
drifted in two days.

Each rule below is a test that reads the tree, in the style of `one_part.rs`. It lands with the
task that needs it, so a rule arrives before the drift it prevents.

- **R1.** Nothing under `crates/` or `app/` names `weaves/`, and no source compiles a weave in
  with `include_str!`. Lands with A1a.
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

1. **Batch 1**, the tasks that wait for nothing: the weave's home, the fixtures, the walk-through's
   comments, the first target, the two boundaries, and the walk-through's row.
2. **Batch 2**, the tasks that follow: the R1 check, the registry test, the design loop's folder,
   the home's repository, the spec, the R2 check, and the character's reading.

**F1a** and **F1b** land whenever the app must run a weave it did not write, which is the same
moment the design loop stops being the only weave it knows.
