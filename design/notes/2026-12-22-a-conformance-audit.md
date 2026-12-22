# A conformance audit of the app against the decisions that state its boundaries

- Date 2026-12-22
- Branch `work/conformance`, from `origin/main` at `e34e862`
- A reading audit. No code and no spec changed.

## What this is

This note reads the app against the decisions that state where one part's job ends and another's
begins: the parts table in `AGENTS.md:29`, and ADRs 0009, 0032, 0033, 0034, 0035, 0036, and 0037.
It reports what the code does, with `file:line`, and how much each fault matters. It fixes nothing.

A fault here is a part doing another part's job. Where a decision allows what looks like a fault,
this note says so, and the fault stands only where a decision does not allow it.

## 1. The violations, worst first

### 1. A weave lives in the app's own tree (0037)

0037 says the app holds no weave of its own, and that `weaves/design-loop` and `weaves/walk-through`
leave this repository for their own. Both stand in the tree.

- `crates/server/src/design_loop.rs:52` to `:181` compiles the design-loop weave into the app's
  binary with 33 `include_str!` calls over `weaves/design-loop/`: the weavecode file, ten leaves,
  seven libraries, five mechanical files, six prompts, the guidelines, two scripts, `versions`, and
  the `Brewfile`. The app runs that weave from nowhere but its own source tree.
- `crates/server/src/design_loop.rs:24` to `:35` hard-codes the weave's token variable, port,
  weavecode filename, and data folder.
- `weaves/walk-through/` stands in the tree, and `AGENTS.md:35` states its home is there. The walk
  tests read it at `crates/walk/tests/common/mod.rs:302`.
- `targets/first-page/` stands in the tree, which 0037 says leaves for its own repository.

This matters the most. The app cannot ship a newer weave without a newer app, and a person cannot
point it at their copy. This is the fault 0037 exists to end, and the newest decision.

### 2. The core keeps a notion of a tree (0034)

0034 says the core keeps no notion of a tree, and names four functions that go. All four stand.

- `crates/service/src/core.rs:3734` `Core::folder_for` chooses which tree a run works in, from a
  registry the app builds and hands round (`core.rs:3735` `self.settings.registry.folders()`,
  `crates/service/src/resources.rs:1865` `Registry::folders`).
- `crates/service/src/core.rs:3777` `Core::open_place` opens a place on a branch.
- `crates/service/src/core.rs:3859` `Core::start_with` carries the process's first message.
- `crates/service/src/core.rs:1214` `Core::land_through_merge` lands an accept as a merge.

0034 allows part of the last one: the accept's refusal rule (a fresh green gate for that sha) stays
in the app, so the gate-fresh check inside `land_through_merge` is not a fault. The merge it
performs is the process's. 0034 also defers the whole move: "Not before a working example." This is
the state the decision is correcting on a schedule, not a fresh fault. It still matters, because
`folder_for` is a policy the core holds, and 0034 says the core has no business holding one.

### 3. The domain keeps a notion of a tree (0034)

0034 says the app's domain holds no notion of a tree at all, and names each place that goes.

- `crates/domain/src/resource.rs:29` `Kind::Folder`, with its words at `:45` and `:61`.
- `crates/domain/src/practice.rs:65` `RequiredKind::Folder`, and `:501` reads it.
- `crates/domain/src/entry.rs:292` the `folder` field of `Change::Gate`, and `:306` the `folder`
  field of `Change::Merge`.
- `crates/domain/src/evidence.rs:169` the `folder` field of `Pointer`.

0034 leaves the last one open: evidence cites `folder/path@rev:lines`, and the decision says that
sense belongs to knowledge, settled when the process moves. `Pointer.folder` is a note, not a fault.
The decision names the other three as things that go.

### 4. The specs still describe the tree process (0034)

0034 says the `FOLD-*` family, `GATE-run`, `GATE-fresh`, `MERGE-once`, `MERGE-conflict`, and
`MERGE-after` describe a process and move to the weave that carries it.

- `specs/06-resources.md:263` to `:388` holds fourteen `FOLD-*` ids.
- `specs/03-service.md:431` to `:439` holds `GATE-run`, `GATE-fresh`, `MERGE-once`, `MERGE-conflict`,
  and `MERGE-after`.
- `specs/03-service.md:318` names the folder seam in the run's prose.

This matters because the spec is the normative layer, so a process the app no longer owns still
reads as the app's.

### 5. One adapter answers to four names (0036)

0036 says one adapter has four names and gets one. It still has four.

- `crates/ports/src/lib.rs:16` to `:30` exports the folder seam as `forge`, `folders`, and `places`,
  beside `folder` at `:7`. The same trait and its messages go out under each name.

### 6. Six resource kinds stand (0036)

0036 says the kinds fall to what the nouns need. The nouns are Character, Weave, and Knowledge, with
the adapters a person configures.

- `crates/domain/src/resource.rs:21` to `:35` still holds `Provider`, `Mailbox`, and `Folder` as
  kinds. 0036 makes `Provider` a character's setting, `Folder` leave, and `Mailbox` an adapter's
  configuration.

### 7. Purge-list words stand as live concepts (0036, glossary)

The glossary's purge list (`design/glossary.md:15`) names thirteen words. These stand as concepts,
not as quoted history.

- `workspace` is a real field: `crates/service/src/practice.rs:47` and `:51` (import), `:82` and
  `:88` (clone), `:120` (remove), and `crates/domain/src/practice.rs:48`, `:183`, `:189`. It also
  reads in `specs/03-service.md`, `specs/06-resources.md`, and `specs/09-practice.md`.
- `dispatcher` reads in code and spec: `crates/service/src/assignments.rs:31`, `:34`,
  `crates/service/src/calls.rs:31`, `crates/service/src/dispatch.rs:227`, `specs/03-service.md:221`.
  The service module is `dispatch`, which the parts table allows; the noun `dispatcher` is the
  purge word.
- `channel`, `thread`, `message`, and `attachment` are the channels crate's own words:
  `crates/channels/src/lib.rs:2` to `:4`, and `specs/07-channels.md:1` to `:30` defines each.
  `AGENTS.md:36` gives the part's job as "email as the first channel: mailbox accounts, threads,
  messages, and the mail port", so the parts table itself carries the purge words.
- `intake` reads in `specs/09-practice.md`.
- `practice` and `routine` stand across the domain, the service, and `specs/09-practice.md`. 0035
  parks practice, so these are a note, not a fault: parking keeps the words where they are.

### 8. A weave's own words live in the app's design notes (0033)

0033 says a weave's own words live with the weave, and that the app's design notes are for the app.

- `design/notes/2026-12-14-weaves.md`, `design/notes/2026-12-21-driving-the-app.md`,
  `design/notes/2026-12-21-how-a-wave-runs.md`, `design/notes/2026-12-21-the-run-needs-a-place.md`,
  `design/notes/2026-12-21-what-to-build-first.md`, `design/notes/2026-12-15-mvp.md`,
  `design/notes/2026-12-17-local-model.md`, and `design/notes/README.md` each name the design loop
  and its steps.

### 9. stol's document format reads as the app's (0033, 0037)

`specs/11-weaves.md` describes a weave's body, its settings, and its token: `WEAVE-runs` at `:427`,
`WEAVE-env` at `:82`, `WEAVE-token` at `:78`. `crates/server/src/design_loop.rs:24` to `:35` repeats
the shape in code.

This is a question, not automatically a fault. 0033 point 1 makes loading, running, and interfacing
with a weave the app's knowledge, so the app needs the `runs` shape to start a process and the
`env` shape to hand settings over. What the app does not need is a weave's own words, and a weave's
settings are its own. Which of these lines the app must state, and which the weave can say, is not
settled here.

### 10. Seams for purged concepts stand (0036)

The seam list becomes Weave, Knowledge, Store, and the adapters. These seams describe concepts the
glossary purges.

- `design/seams/folder.md` and `design/seams/practice.md` describe a tree and a practice.
- `design/seams/channels.md` describes a channel.

## 2. Which boundaries a test or a build error holds

Held by a test:

- "Only the system part names a system" (0025). `crates/system/tests/one_part.rs:429`
  `no_source_outside_the_part_names_a_system` reads the workspace's Rust source and fails on each
  place outside the part that names a system. It passes, with its six companion tests, in
  `cargo test -p thread-flow-system` (7 passed).

Held by the crate graph, not by a check:

- "The domain has no IO" (0009, the parts table). `crates/domain/Cargo.toml` depends only on
  `serde` and `serde_json`, so the domain cannot reach a store. Nothing fails if a later change adds
  an IO crate: the boundary holds by the absence of a dependency, not by a build error. Decision
  0009 says a forbidden dependency becomes a build error, and no such check exists in
  `crates/xtask/src/` or the tests.

Held by nothing:

- 0034, "the app's domain holds no notion of a tree". No test reads the domain for a tree, and the
  domain still holds `Kind::Folder`, `RequiredKind::Folder`, and the `folder` fields of `Gate` and
  `Merge`.
- 0037, "the app holds no weave". No test reads the tree for a weave, and `design_loop.rs` compiles
  one in.
- 0032, "knowledge is a portion behind one seam". The built-in index sits behind the seam
  (`crates/persistence/src/knowledge_index.rs:316` `impl Knowledge for SqliteKnowledgeIndex`), so it
  holds by placement. No test fails if a second store appears in the app.
- 0036, "one adapter, one name", and the purge list. No test reads either.
- 0033, "a weave's own words live with the weave". No test reads `design/notes/` for one.

## 3. The first three to fix

1. **0037.** Take the weave out of the app's tree: the 33 `include_str!` calls in
   `design_loop.rs`, `weaves/walk-through/`, and `targets/first-page/`. The app then loads a weave
   from wherever it sits, and a newer weave ships without a newer app.
2. **0034.** Move `folder_for`, `open_place`, `start_with`, and `land_through_merge` out of the
   core, and the folder registry with them. The core then holds no list of trees and no policy that
   chooses one.
3. **0036.** Give the place adapter one name, and let the kinds fall to Character, Weave, and
   Knowledge. Two vocabularies for one thing is the confusion 0036 exists to end.

## What this audit could not judge

- Whether the app must state a weave's `runs`, `env`, and token shape, or whether the weave can say
  it (item 9). 0033 makes loading and running a weave the app's knowledge, so some of it belongs to
  the app. The line is not drawn in a decision.
- `Pointer.folder` in `crates/domain/src/evidence.rs:169`. 0034 leaves this open on purpose, so it
  stands as neither held nor a fault until the process moves.
- Whether the parked practice words count against the purge list. 0035 parks practice, so the words
  stay, and the glossary marks them for a later change.
