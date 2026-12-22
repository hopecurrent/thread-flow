# The tree leaves the app

Date: 2026-12-22

Follows decision 0034, and the conformance audit of the same date (pull request #138). The audit
found this app standing behind five decisions, and this note takes the tree: the app's core and its
domain hold no notion of a tree, and the specs that describe the tree process move to the weave that
carries it.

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

## The tasks

A task is one change, one sitting, one reviewable diff. Each task names what changes, the files it
touches, what it depends on, what holds it afterwards, and its size. The tasks sit in lanes. A lane
is a set of tasks that can run at once without touching the same file, and the person runs one agent
per lane in its own worktree. Two tasks that touch one file sit in different lanes, and the order
below says which goes first.

### Lane A, the core stops holding a tree (0034)

**A1. The accept's refusal keeps a home without a tree.** 0034 point 7 keeps the refusal: an accept
whose gate evidence is absent, red, or for another sha is still refused, and how to express that
once the core has no tree to ask about is the first thing to design here. Files: a new
`design/decisions/` entry, and `specs/03-service.md:431-439` (`GATE-fresh`). Depends on the working
example. The accept tests hold it. Size M.

**A2. The core stops choosing a tree.** `folder_for` at `crates/service/src/core.rs:3729-3772`,
`open_place` at `:3774-3816`, `start_with` at `:3859-4047`, `land_through_merge` at `:1214-1342`, and
`audit_folder` at `:4448-4478` go, with their callers at `:1186`, `:1762`, `:1989`, `:3379`,
`:3834-3844`, and `:3961`. The gate-fresh refusal A1 designed stays. File: `crates/service/src/core.rs`.
Depends on A1. R1 holds it. Size L.

**A3. The folder registry leaves the service.** `Registry::folders`, `folder`, `folder_named`,
`add_folder`, and `remove_folder` at `crates/service/src/resources.rs:1863-1983`, the `folders` field
at `:1512`, and the load at `:1685-1697` go, with the Settings operations at
`crates/service/src/settings.rs:91` and `:211`, and the adapter's `.following(...)` at
`crates/server/src/run.rs:901`. Files: `crates/service/src/resources.rs`,
`crates/service/src/settings.rs`, `crates/server/src/run.rs`. Depends on A2. R1 holds it. Size M.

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

**A6c. The app's settings test follows.** `app/screens/test/settings.test.ts:660`. Its file is that one.
Depends on A6a and A6b. Size XS.

**A6d. The app's views test follows.** `app/screens/test/views.ts:465`. Its file is that one. Depends on
A6a and A6b. Size XS.

### Lane B, the domain holds no tree (0034)

**B1. `Kind::Folder` leaves the resource kind.** `crates/domain/src/resource.rs:21-63`, and the
service's use of it at `crates/service/src/resources.rs:1687`, `:1905`, `:1948`, and `:1981`.
Depends on A3. R2 holds it. Size S.

**B2. `RequiredKind::Folder` leaves the practice.** `crates/domain/src/practice.rs:55-76`, and the
read at `:501`, with `crates/service/src/practice.rs:241-248`. Depends on B1. R2 holds it. Size S.

**B3. The `folder` fields leave `Gate` and `Merge`.** `crates/domain/src/entry.rs:288-311`, the
writes and reads at `crates/persistence/src/sqlite.rs:330-350` and `:539-556`, and each site that
builds or reads the field: `crates/service/src/cards.rs:386-416`, `crates/service/src/attention.rs:156`,
and `crates/service/src/core.rs:5110-5120`. Depends on A2. R2 holds it. Size M.

**B4. `Pointer.folder` leaves the name.** `crates/domain/src/evidence.rs:166-185`. 0034 leaves this
open: evidence cites `folder/path@rev:lines`, and the decision says that sense belongs to knowledge,
settled when the process moves. Depends on the process's move. R2 holds it. Size S.

**B5. The domain's kind tests.** `crates/domain/tests/resource.rs:19` and `:20`. Its file is that one.
Depends on B1. Size XS.

**B6a. The domain's practice kind test.** `crates/domain/tests/practice.rs:445`. Its file is that one.
Depends on B2. Size XS.

**B6b. The service's practice kind test.** `crates/service/tests/practice.rs:124`. Its file is that one.
Depends on B2. Size XS.

**B7. The persistence fixture's gate and merge.** `crates/persistence/tests/common/store.rs:361`,
`:372` and `:383`. Its file is that one. Depends on B3. Size XS.

**B8a. The protocol's gate and merge views leave.** `crates/protocol/src/lib.rs:1719` and `:1892`.
File: `crates/protocol/src/lib.rs`. Depends on B3, and it follows A5 in the same file. Size XS.

**B8b. The app's generated gate and merge views leave.** `app/generated/GateView.ts` and
`app/generated/MergeView.ts`. Depends on B3. Size XS.

**B8c. The app's card-change test follows.** `app/screens/test/card-change.test.ts:30`. File: that
one. Depends on B8a and B8b. Size XS.

**B9. The auditor's pointer read.** `crates/service/src/auditor.rs:158` and `:160`. Its file is that one.
Depends on B4. Size XS.

**B10a. The service's folder tests leave.** `crates/service/tests/folders.rs`. Its file is that one.
Depends on A3c. Size XS.

**B10b. The service's knowledge tests leave their folder.** `crates/service/tests/knowledge.rs:52`,
`:53`, `:85` and `:235`. Its file is that one. Depends on A3c. Size XS.

**B10c. The service's folder-settings tests leave.** `crates/service/tests/folder_settings.rs:88`,
`:97` and `:101`. Its file is that one. Depends on A3c. Size XS.

**B10d. The service's practice test leaves its folder.** `crates/service/tests/practice.rs:67`. Its file is that one. Depends on A3c. Size XS.

**B10e. The service's tape test leaves its folder.** `crates/service/tests/design_loop_tape.rs:85`.
Its file is that one. Depends on A3c. Size XS.

**B10f. The service's test fixtures leave their folder.** `crates/service/tests/common/mod.rs:618`.
Its file is that one. Depends on A3c. Size XS.

**B10g. The server's folder tests leave.** `crates/server/tests/folder.rs:513` and `:542`. File: that
one. Depends on A3c. Size XS.

### Lane C, the specs stop describing the tree process (0034)

**C1. The `FOLD-*` family leaves the spec.** `specs/06-resources.md:261-388`, and the folder seam in
the run's prose at `specs/03-service.md:318`. Depends on A3. R3 holds it. Size M.

**C2. `GATE-*` and `MERGE-*` leave the spec.** `specs/03-service.md:431-439`. Depends on A1. R3 holds
it. Size S.

### Lane D, one adapter, one name (0036)

**D1. The place adapter gets one name.** `crates/ports/src/lib.rs:7-30` exports the seam as `folder`,
`forge`, `folders`, and `places`; one name stays. `crates/server/src/folder.rs:52-60` holds the same
adapter under four type aliases. Files: `crates/ports/src/lib.rs`, `crates/server/src/folder.rs`.
Starts at once. R4 holds it. Size M.

**D2. The core stops reaching for `Forge`.** `crates/service/src/core.rs:49`, `:255` and `:274`.
File: `crates/service/src/core.rs`. Depends on D1, and it follows A2 and A4a in the same file.
Size XS.

### Lane E, the words follow (0034, 0036)

**E1. The glossary's `folder` row leaves.** `design/glossary.md:66`, and the resource row at `:36`
that names a folder. Depends on A3 and B1. R5 holds it. Size S.

**E2. The folder seam is rewritten.** `design/seams/folder.md` describes the tree as a resource; it
becomes the place adapter's one name and the ability it answers for. Depends on D1. R5 holds it.
Size M.

### Lane F, the checks for each boundary (r1 to r4)

**F1. The R1 check.** A new test reads `crates/service/src/core.rs` for the tree policy, in the style
of `crates/system/tests/one_part.rs`. File: a new `crates/xtask/tests/tree.rs`. Depends on A3. The
check holds it. Size S.

**F2. The R2 check.** A new test reads `crates/domain/` for a tree. File: a new
`crates/xtask/tests/domain_tree.rs`. Depends on B3. The check holds it. Size S.

**F3. The R3 check.** A new test reads `specs/` for `FOLD-*`, `GATE-*`, and `MERGE-*`. File: a new
`crates/xtask/tests/tree_words.rs`. Depends on C2. The check holds it. Size S.

**F4. The R4 check.** A new test reads `crates/ports/` for the four names. File: a new
`crates/xtask/tests/one_name.rs`. Depends on D1. The check holds it. Size XS.

## The lanes

- **Lane A** holds A1, A2, and A3, the core stops holding a tree.
- **Lane B** holds B1 to B4, the domain holds no tree.
- **Lane C** holds C1 and C2, the specs stop describing the tree process.
- **Lane D** holds D1, one adapter, one name.
- **Lane E** holds E1 and E2, the words follow.
- **Lane F** holds F1 to F4, the checks for each boundary.

**D1 starts at once**, because it moves no process and names no tree. An agent can write the four
checks at once as tests that fail until their fix lands. Everything else waits on the working example
that 0034 requires, or on a task that does.

## The collision surface

Two files sit in more than one task. Each pair sits in two lanes, and the order below says which
goes first.

- `crates/service/src/core.rs` sits in A2 (Lane A) and B3 (Lane B). A2 goes first: it removes the
  functions that build `Gate` and `Merge`, so B3 then removes the field from the sites that remain.
- `specs/03-service.md` sits in A1 (Lane A) and C2 (Lane C). A1 goes first: it designs the refusal
  and rewrites `GATE-fresh`, and C2 then removes the `GATE-*` and `MERGE-*` lines that remain.

**The audit's tasks add collisions, and this is their order.** `crates/service/src/core.rs` now sits
in A2, A4a, B3 and D2, and A2 goes first, then A4a, then B3, then D2. `crates/service/src/settings.rs`
sits in A3a and A4b, and A3a goes first. `crates/protocol/src/lib.rs` sits in A5 and B8a, and A5 goes first because it
removes the folder operations and B8a then removes what remains.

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
  with B3.
- **R3.** The specs describe no tree process: no `FOLD-*`, `GATE-*`, or `MERGE-*`. A test reads
  `specs/` for those ids. Lands with C2.
- **R4.** One adapter has one name: `crates/ports/` exports the place seam under one name, not
  `folder`, `forge`, `folders`, and `places`. A test reads `crates/ports/` for the aliases. Lands
  with D1.
- **R5.** The glossary's `folder` row leaves the design: no `folder` concept stands in the app's code
  or its specs, except the ability's one name. Lands with E1.

## Order

1. **D1**, the adapter's one name, and the four checks, which can start now.
2. **A1**, the accept's refusal designed without a tree, once the working example exists.
3. **A2**, the core stops choosing a tree, with **R1**.
4. **A3**, the folder registry leaves the service.
5. **B1** to **B4**, the domain, with **R2**.
6. **C1** and **C2**, the specs, with **R3**.
7. **E1** and **E2**, the words.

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
