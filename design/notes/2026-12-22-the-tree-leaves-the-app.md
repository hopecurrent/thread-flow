# The tree leaves the app

Date: 2026-12-22

Follows decision 0034, and the conformance audit of the same date (pull request #138). The audit
found this app standing behind five decisions, and this note takes the tree: the app's core and its
domain hold no notion of a tree, and the specs that describe the tree process move to the weave that
carries it.

The design has moved since this plan was written. The design note of 2026-12-23 and ADRs 0039
(candidate and canon) and 0040 (three stores) add concepts that do not touch this work directly. The
tree leaves the app whether the storage is one SQLite file or three, and a candidate/canon split
does not reach the core's removal of a folder policy. The plan operates under ADR 0034, which is
unaltered. Its tasks, lanes, and batches are still correct. The ten settled decisions of 2026-12-23
are recorded in the design note; none of them alters a task named here.

The audit's other findings belong to the weave's own note (pull request #139): the weave held in the
app's tree, the design loop's `include_str!` calls, stol's document format in the spec, and the
weave's own words in the app's design notes. This note moves the tree out, and nothing else.

## What stands in the way

- The core keeps a policy that chooses a tree. `Core::folder_for` at `crates/service/src/core.rs:3734`
  picks which tree a run works in, from the registry at `:3740`; `Core::open_place` at `:3777` opens a
  place on a branch; `Core::start_with` at `:3859` carries the process's first message; and
  `Core::land_through_merge` at `:1214` lands an accept as a merge. Seven more places call
  `folder_for`: `:1186`, `:1762`, `:1989`, `:3379`, `:3834`, `:3844`, and `:3961`. The audit did not
  name a fifth, `audit_folder` at `:4448`, which picks a tree for the auditor by the same policy.
- The folder registry the app builds and hands round. `Registry::folders` at
  `crates/service/src/resources.rs:1866` and `add_folder` at `:1887` hold the person's folders; the
  `folders` field sits at `:1512`, filled at `:1685-1697`. The core holds it as `Settings.registry`
  (`crates/service/src/core.rs:124`), and the git adapter follows it (`crates/server/src/run.rs:901`).
- The domain keeps a notion of a tree. `Kind::Folder` at `crates/domain/src/resource.rs:29`, with its
  words at `:45` and `:61`; `RequiredKind::Folder` at `crates/domain/src/practice.rs:65`, read at
  `:501`; the `folder` field of `Change::Gate` at `crates/domain/src/entry.rs:292` and of
  `Change::Merge` at `:306`; and the `folder` field of `Pointer` at `crates/domain/src/evidence.rs:169`.
- The specs still describe the tree process. Fourteen `FOLD-*` ids at `specs/06-resources.md:263-388`,
  and `GATE-run`, `GATE-fresh`, `MERGE-once`, `MERGE-conflict`, and `MERGE-after` at
  `specs/03-service.md:431-439`. The run's prose names the folder seam at `specs/03-service.md:318`.
- One adapter answers to four names. `crates/ports/src/lib.rs:7` exports the seam as `folder`, and
  `:16-30` re-exports it as `forge`, `folders`, and `places`.
- The persistence keeps the tree in the entry. `crates/persistence/src/sqlite.rs:330-350` writes the
  `folder` field of `Gate` and `Merge`, and `:539-556` reads it back.
- The words still describe a tree. The glossary keeps a `folder` row at `design/glossary.md:66`, and
  `design/seams/folder.md` describes the tree as a resource the person registers.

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

### Lane A, the core stops holding a tree (0034)

**A1. The accept's refusal keeps a home without a tree.** The plan's A1 said the refusal stays, and
that "how to express that once the core has no tree to ask about is the first thing to design
here." File: a new `design/decisions/` entry. Depends on the working example. The accept tests hold
it. Size S.

**A2. The core stops choosing a tree.** `folder_for` at `crates/service/src/core.rs:3734-3772`,
`open_place` at `:3777-3816`, `start_with` at `:3859-4047`, `land_through_merge` at `:1214-1342`,
and `audit_folder` at `:4448-4480` go, with their callers at `:1186`, `:1762`, `:1989`, `:3379`,
`:3834`, `:3844`, `:3961`, and the folder list at `:1835`. File: `crates/service/src/core.rs`.
Depends on A1, because the accept tests cannot pass until the refusal is re-homed. Held by F1.
Size L. One file, so it stays one task.

**A3a. The Settings folder operations leave.** `SettingsOp::AddFolder` and
`SettingsOp::RemoveFolder` at `crates/service/src/settings.rs:211-221`, and the `folders` row at
`:91`, go. File: `crates/service/src/settings.rs`. Starts at once. Held by A3c, which lands after
it. Size XS.

**A3b. The adapter stops following the registry.** The `.following(...)` at
`crates/server/src/run.rs:902` and the folder loop at `:905` go. File: `crates/server/src/run.rs`.
Waits on A1, which corrects this note's earlier claim that it starts at once. An agent doing this task
found the accept test `fold_place_work_in_a_folder_just_added_lands_on_the_persons_accept` faults with
"there is no folder code" once the loop goes, and A1 owns that test. Held by A3c. Size XS.

**A3c. The folder registry leaves the service.** `Registry::folders`, `folder`, `folder_named`,
`add_folder`, and `remove_folder` at `crates/service/src/resources.rs:1863-1983`, the `folders`
field at `:1512`, and the load at `:1685-1697` go. File: `crates/service/src/resources.rs`.
Depends on A2, A3a, A3b, and B2a, because the code does not compile until every caller stops using
the registry. Held by F1. Size S.

**A4a. The core stops reading the folder registry.** The readers at `crates/service/src/core.rs:1835`,
`:1992`, `:3206` and `:5684` go. File: `crates/service/src/core.rs`. Depends on A3c, and it follows
A2 in the same file. Size XS.

**A4b. Settings stops reading the folder registry.** The readers at `crates/service/src/settings.rs:215`
and `:222` go. File: `crates/service/src/settings.rs`. Depends on A3c, and it follows A3a in the same
file. Size XS.

**A4c. The server's adapter stops reading the folder registry.** `crates/server/src/folder.rs:203`.
File: `crates/server/src/folder.rs`. Depends on A3c. Size XS.

**A4d. The server's run stops following the registry.** `crates/server/src/run.rs:905`. File:
`crates/server/src/run.rs`. Depends on A3c. Size XS.

**A5. The protocol's folder operations leave.** Five sites at `crates/protocol/src/lib.rs:555`, `:656`,
`:661`, `:918` and `:957`. File: `crates/protocol/src/lib.rs`. Depends on A3c. Size S. One file, so it
stays one task.

**A6a. The app's folder screen leaves.** `app/screens/src/screens/settings.ts:799`, `:801` and `:806`.
File: `app/screens/src/screens/settings.ts`. Depends on A5. Size XS.

**A6b. The app's generated folder types leave.** `app/generated/SettingsOp.ts:90`,
`app/generated/SettingsView.ts:44`, `app/generated/FolderRow.ts` and `app/generated/FolderInput.ts`.
Depends on A5. Size S. The generator writes this set together, so they stay one task.

**A6c. The app's settings test follows.** `app/screens/test/settings.test.ts:660`. Its file is that
one. Depends on A6a and A6b. Size XS.

**A6d. The app's views test follows.** `app/screens/test/views.ts:465`. Its file is that one. Depends
on A6a and A6b. Size XS.

### Lane B, the domain holds no tree (0034)

**B1. `Kind::Folder` leaves the resource kind.** `crates/domain/src/resource.rs:21-63`. The
service's use of it sits in the folder methods A3c removes, so this task names one file. Depends on
A3c, because the code does not compile until the kind's last use goes. Held by F2. Size XS.

**B2a. The practice stops asking for a folder.** The `RequiredKind::Folder` arm of `present` at
`crates/service/src/practice.rs:241-248` goes. File: `crates/service/src/practice.rs`. Starts at
once. Held by B2b. Size XS.

**B2b. `RequiredKind::Folder` leaves the practice.** `crates/domain/src/practice.rs:55-76` and the
read at `:501`. Depends on B2a, because the code does not compile until the arm goes. Held by F2.
Size XS.

**B3a. The `folder` field leaves `Gate` and `Merge`.** `crates/domain/src/entry.rs:288-311`. Starts
at once. Held by F2. Size XS.

**B3b. The store stops keeping the field.** `crates/persistence/src/sqlite.rs:330-350` and
`:539-556`. Depends on B3a, because the code does not compile until the field goes. Held by F2.
Size XS.

**B3c. The card view stops reading the field.** `crates/service/src/cards.rs:386-416`. Depends on
B3a. Held by F2. Size XS.

**B3d. The attention view stops reading the field.** `crates/service/src/attention.rs:150-160`.
Depends on B3a. Held by F2. Size XS.

**B3e. The core stops writing the field.** `crates/service/src/core.rs:5110-5120`. Depends on B3a.
Held by F2. Size XS. This file also carries A2, so the two tasks sit in different batches.

**B4. `Pointer.folder` leaves the name.** `crates/domain/src/evidence.rs:166-185`. 0034 leaves this
open: evidence cites `folder/path@rev:lines`, and the decision says that sense belongs to knowledge,
settled when the process moves. Depends on the process's move. Held by F2. Size S.

**B5. The domain's kind tests.** `crates/domain/tests/resource.rs:19` and `:20`. Its file is that one.
Depends on B1. Size XS.

**B6a. The domain's practice kind test.** `crates/domain/tests/practice.rs:445`. Its file is that one.
Depends on B2. Size XS.

**B6b. The service's practice kind test.** `crates/service/tests/practice.rs:124`. Its file is that
one. Depends on B2. Size XS.

**B7. The persistence fixture's gate and merge.** `crates/persistence/tests/common/store.rs:361`,
`:372` and `:383`. Its file is that one. Depends on B3. Size XS.

**B8a. The protocol's gate and merge views leave.** `crates/protocol/src/lib.rs:1719` and `:1892`.
File: `crates/protocol/src/lib.rs`. Depends on B3, and it follows A5 in the same file. Size XS.

**B8b. The app's generated gate and merge views leave.** `app/generated/GateView.ts` and
`app/generated/MergeView.ts`. Depends on B3. Size XS.

**B8c. The app's card-change test follows.** `app/screens/test/card-change.test.ts:30`. Its file is
that one. Depends on B8a and B8b. Size XS.

**B9. The auditor's pointer read.** `crates/service/src/auditor.rs:158` and `:160`. Its file is that
one. Depends on B4. Size XS.

**B10a. The service's folder tests leave.** `crates/service/tests/folders.rs`. Its file is that one.
Depends on A3c. Size XS.

**B10b. The service's knowledge tests leave their folder.** `crates/service/tests/knowledge.rs:52`,
`:53`, `:85` and `:235`. Its file is that one. Depends on A3c. Size XS.

**B10c. The service's folder-settings tests leave.** `crates/service/tests/folder_settings.rs:88`,
`:97` and `:101`. Its file is that one. Depends on A3c. Size XS.

**B10d. The service's practice test leaves its folder.** `crates/service/tests/practice.rs:67`. Its
file is that one. Depends on A3c. Size XS.

**B10e. The service's tape test leaves its folder.** `crates/service/tests/design_loop_tape.rs:85`.
Its file is that one. Depends on A3c. Size XS.

**B10f. The service's test fixtures leave their folder.** `crates/service/tests/common/mod.rs:618`.
Its file is that one. Depends on A3c. Size XS.

**B10g. The server's folder tests leave.** `crates/server/tests/folder.rs:513` and `:542`. Its file is
that one. Depends on A3c. Size XS.

### Lane C, the specs stop describing the tree process (0034)

**C1. The `FOLD-*` family leaves the spec.** `specs/06-resources.md:261-388`. Depends on A3c. Held
by F3. Size S.

**C2. The tree-process lines leave `specs/03-service.md`.** The `GATE-*` and `MERGE-*` lines at
`specs/03-service.md:431-439`, the folder seam in the run's prose at `:318`, and the `GATE-fresh`
refusal A1 designs. Depends on A1 and A3c. Held by F3. Size S. This task absorbs the spec half of
the plan's A1 and the second file of the plan's C1: all three edit one file, so they are one task.

### Lane D, one adapter, one name (0036)

**D1a. The ports crate hands the seam out under one name.** The `place` re-export list at
`crates/ports/src/lib.rs:26-29` and the aliases at `crates/ports/src/place.rs:507-513`. Depends on
D1b, because the code does not compile until the adapter's aliases go. Held by F4. Size S.

**D1b. The adapter's aliases leave.** `crates/server/src/folder.rs:52` and the aliases beside it.
Starts at once. Held by F4. Size XS.

**D2. The core stops reaching for `Forge`.** `crates/service/src/core.rs:49`, `:255` and `:274`.
File: `crates/service/src/core.rs`. Depends on D1, and it follows A2 and A4a in the same file.
Size XS.

### Lane E, the words follow (0034, 0036)

**E1. The glossary's `folder` row leaves.** `design/glossary.md:66`, and the resource row at `:36`
that names a folder. Depends on A3c and B1. Held by review. Size XS.

**E2. The folder seam is rewritten.** `design/seams/folder.md` describes the tree as a resource; it
becomes the place adapter's one name and the ability it answers for. Depends on D1a. Held by
review. Size S.

### Lane F, the checks for each boundary (r1 to r4)

**F1. The R1 check.** A new test reads `crates/service/src/core.rs` for the tree policy, in the
style of `crates/system/tests/one_part.rs`. File: a new `crates/xtask/tests/tree.rs`. Depends on
A2, because the check cannot pass until the policy goes. The check holds it. Size S.

**F2. The R2 check.** A new test reads `crates/domain/` for a tree. File: a new
`crates/xtask/tests/domain_tree.rs`. Depends on B3a, because the check cannot pass until the field
goes. The check holds it. Size S.

**F3. The R3 check.** A new test reads `specs/` for `FOLD-*`, `GATE-*`, and `MERGE-*`. File: a new
`crates/xtask/tests/tree_words.rs`. Depends on C1 and C2, because the check cannot pass until the
ids go. The check holds it. Size S.

**F4. The R4 check.** A test reads `crates/ports/` for the aliases. File:
`crates/xtask/tests/one_name.rs`, which already holds this boundary on `main`; this task confirms
it still reads the place seam under one name. Depends on D1a. The check holds it. Size XS.

## The compile-sets

Two sets of files must move together to compile. Each set is one batch, and the tasks in it are one
file each.

- **The folder field.** `crates/domain/src/entry.rs` (B3a) removes the field, and the code does not
  compile until `crates/persistence/src/sqlite.rs` (B3b), `crates/service/src/cards.rs` (B3c),
  `crates/service/src/attention.rs` (B3d), and `crates/service/src/core.rs` (B3e) stop reading and
  writing it.
- **The folder registry.** `crates/service/src/resources.rs` (A3c) removes the methods, and the code
  does not compile until `crates/service/src/settings.rs` (A3a), `crates/server/src/run.rs` (A3b),
  `crates/service/src/core.rs` (A2), and `crates/service/src/practice.rs` (B2a) stop calling them.
  A3a and A3b can land first, because a method with no caller still compiles.

## The batches

A batch is one pull request whose files are disjoint, so one CI cycle carries every task in it. No
two tasks in a batch touch one file.

| batch | tasks | files | size |
|---|---|---|---|
| 1 | A1, A2, A3a, A3b, B2a, B4, C1, D1b, E1, E2, F1 | the decision, `crates/service/src/core.rs`, `crates/service/src/settings.rs`, `crates/server/src/run.rs`, `crates/service/src/practice.rs`, `crates/domain/src/evidence.rs`, `specs/06-resources.md`, `crates/server/src/folder.rs`, `design/glossary.md`, `design/seams/folder.md`, `crates/xtask/tests/tree.rs` | 11 |
| 2 | A3c, B1, B2b, B3a, B3b, B3c, B3d, B3e, C2, D1a, F2, F3, F4 | `crates/service/src/resources.rs`, `crates/domain/src/resource.rs`, `crates/domain/src/practice.rs`, `crates/domain/src/entry.rs`, `crates/persistence/src/sqlite.rs`, `crates/service/src/cards.rs`, `crates/service/src/attention.rs`, `crates/service/src/core.rs`, `specs/03-service.md`, `crates/ports/src/lib.rs`, `crates/xtask/tests/domain_tree.rs`, `crates/xtask/tests/tree_words.rs`, `crates/xtask/tests/one_name.rs` | 13 |
| 3 | A4b, A4c, A4d, A5, A6a, A6b, A6c, A6d, B5, B6a, B6b, B7, B8a, B8b, B8c, B9, B10a, B10b, B10c, B10d, B10e, B10f, B10g | `crates/service/src/settings.rs`, `crates/server/src/folder.rs`, `crates/server/src/run.rs`, `crates/protocol/src/lib.rs`, `app/screens/src/screens/settings.ts`, the `app/generated` set, `app/screens/test/settings.test.ts`, `app/screens/test/views.ts`, `crates/domain/tests/resource.rs`, `crates/domain/tests/practice.rs`, `crates/service/tests/practice.rs`, `crates/persistence/tests/common/store.rs`, `app/screens/test/card-change.test.ts`, `crates/service/src/auditor.rs`, `crates/service/tests/folders.rs`, `crates/service/tests/knowledge.rs`, `crates/service/tests/folder_settings.rs`, `crates/service/tests/design_loop_tape.rs`, `crates/service/tests/common/mod.rs`, `crates/server/tests/folder.rs` | 23 |
| 4 | A4a, D2 | `crates/service/src/core.rs` | 2 |

The plan needed seven cycles before, one per step of its order. The first cut needed two, and the audit's tasks, split at file boundaries, add two more.

## Tasks that cannot split further

- **A2** is one file, `crates/service/src/core.rs`, and its functions call each other, so it stays
  one task.
- **B3a** removes a struct field, and a struct literal names every field, so the five files of the
  folder field land together. They are five one-file tasks in one batch, not one task.

## The lanes

- **Lane A** holds A1, A2, A3a, A3b, and A3c, the core stops holding a tree.
- **Lane B** holds B1, B2a, B2b, B3a to B3e, and B4, the domain holds no tree.
- **Lane C** holds C1 and C2, the specs stop describing the tree process.
- **Lane D** holds D1a and D1b, one adapter, one name.
- **Lane E** holds E1 and E2, the words follow.
- **Lane F** holds F1 to F4, the checks for each boundary.

**D1b starts at once**, because it moves no process and names no tree. An agent can write the four
checks at once as tests that fail until their fix lands. Everything else waits on the working
example that 0034 requires, or on a task that does.

## The collision surface

One file sits in two tasks, and the pair sits in two batches.

- `crates/service/src/core.rs` sits in A2 (batch 1) and B3e (batch 2). A2 goes first: it removes
  the functions that build `Gate` and `Merge`, so B3e then removes the field from the sites that
  remain.

**The audit's tasks add collisions, and this is their order.** `crates/service/src/core.rs` now sits
in A2, A4a, B3 and D2, and A2 goes first, then A4a, then B3, then D2. `crates/service/src/settings.rs`
sits in A3a and A4b, and A3a goes first. `crates/protocol/src/lib.rs` sits in A5 and B8a, and A5 goes
first because it removes the folder operations and B8a then removes what remains. A task that claims
it starts at once may still break a test another task owns, and that is a wait. A3b learned this by
doing it.

## The rules

A boundary holds only when something holds it. The audit found exactly one boundary in this app with
a check, `no_source_outside_the_part_names_a_system` in `crates/system/tests/one_part.rs`; one with
the crate graph alone, the domain's no-IO boundary; and five with nothing. The tree's boundaries are
among the five, so a rule per boundary is part of the work rather than a bonus.

Each rule below is a test that reads the tree, in the style of `one_part.rs`. It lands with the task
that needs it, so a rule arrives before the drift it prevents.

- **R1.** The core holds no notion of a tree: no function chooses one, and the core never reads the
  folder registry. A test reads `crates/service/src/core.rs` for `folder_for`, `open_place`,
  `start_with`, `land_through_merge`, and `audit_folder`. Lands with A2.
- **R2.** The domain holds no notion of a tree: no `Kind::Folder`, no `RequiredKind::Folder`, and no
  `folder` field on `Gate`, `Merge`, or `Pointer`. A test reads `crates/domain/` for a tree. Lands
  with B3a.
- **R3.** The specs describe no tree process: no `FOLD-*`, `GATE-*`, or `MERGE-*`. A test reads
  `specs/` for those ids. Lands with C2.
- **R4.** One adapter has one name: `crates/ports/` exports the place seam under one name, not
  `folder`, `forge`, `folders`, and `places`. A test reads `crates/ports/` for the aliases. Lands
  with D1a.
- **R5.** The glossary's `folder` row leaves the design: no `folder` concept stands in the app's code
  or its specs, except the ability's one name. Lands with E1.

## Order

## The path today, and what waits

The owner's call. Do the tasks that are genuinely blocked on each other, and park the rest, so the
queue stops being the day's work. Six tasks are on that path, and each waits on the one before it.

1. the accept test that A3b faults, in pull request #177
2. A3b, the adapter stops following the registry, in pull request #172
3. A5, the protocol's folder operations leave
4. A4a, the core's registry readers go
5. A3a, the settings' folder operations go
6. A3c, the registry itself leaves

Everything else here stays parked, and parked has a meaning. No task is withdrawn, none loses its words,
and none goes out today. They resume when those six are in main, because until the registry goes,
each of them guesses at a shape that is about to change. The parked set holds the audit's tasks,
the domain's kinds, the specs, the words, and every check that does not hold one of the six.

The four batches below still describe how the tasks travel together. They do not describe today.

1. **Batch 1**, the tasks that wait for nothing but the working example: the decision, the core's
   policy, the registry's callers, the practice's arm, the evidence pointer, the `FOLD-*` spec, the
   adapter's aliases, the words, and the R1 check.
2. **Batch 2**, the tasks that follow: the registry, the domain's kind and field, the store, and the
   views, the `specs/03-service.md` lines, the ports crate, and the R2, R3, and R4 checks.

**Where 0034 puts this work.** 0034's own words defer the process: "The process moves after one real
run has gone through it end to end (tasks B1 and B3 in `2026-12-21-what-to-build-first.md`)." The
audit reads that as the whole tree move. That run has not happened: the design loop's first run on
this desk stopped in `broken` before any model call
(`weaves/design-loop/notes/2026-12-22-the-first-plumbing-on-this-desk.md`), and the small-target run
of B3 has not run. That leaves the core's move (Lane A) and the spec rewrite that follows it (Lane C)
unable to start now. The domain's kind, the adapter's one name, and the checks do not move the
process, so they can start now; on the audit's wider reading of 0034, nothing here starts until the
working example exists.

## What this note does not take

- The weave held in the app's tree, and stol's document format in the spec, belong to the weave's own
  note (pull request #139).
- The other two resource kinds that 0036 reclassifies, `Provider` as a character's setting and
  `Mailbox` as an adapter's configuration, belong to neither note. This note takes `Folder` out.
- The purge list in `design/glossary.md:15-17` belongs to the weave's own note. The word `folder`
  stands off that list, as a row that leaves the design, and this note takes it.
- The corpus sense of `folder` stays. A knowledge base covers folders, and a `Hit` is a pointer with
  a folder, a path, and a revision (`crates/ports/src/knowledge.rs`). 0032 keeps that sense, so it
  belongs to knowledge, not to this note.
