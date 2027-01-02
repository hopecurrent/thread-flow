# Lanes

The work in this repo, a row for each lane (the spec, WORKING.md, `work-item-file-in-repo`). A
commit that changes a lane's row opens, starts, or closes the lane.

A lane is now one small issue. It touches one file and takes one sitting. Many lanes run at
once when their files do not overlap, so a reader sees what can start now from the rows alone. A
row that cannot split further says so and why.

First written 2026-12-17 from git: each branch on `origin` that is not merged into `main` is a
lane in progress, described by its last commit; a parked one says so. The lanes with no branch
yet are the ones the repo's notes decide and write down.

| id | the work | whose | state | waits on | branch | doc |
|---|---|---|---|---|---|---|
| `every-system` | Thread Flow on every system, with what differs by system in one part, Windows beside Unix, and the pipeline on macOS, Linux, and Windows (pull request #71) Size S. | session | in progress |  | `work/every-system-joined` | design/notes/2026-12-17-every-system.md |
| `model-key` | A provider's key entered in the app and kept in the keychain (the first design loop's piece 1); parked, with the code type-checking and the tests, the settings baselines, and the specs still to write Size S. | session | in progress |  | `feat/the-model-key` | design/notes/2026-12-15-mvp.md |
| `call-cost` | What each model call cost, kept in a table of its own in the store; parked, with the code type-checking and the tests and the specs still to write Size S. | session | in progress |  | `feat/what-a-call-cost` | design/notes/2026-12-15-mvp.md |
| `maildir-saved` | The app calls a reply a Maildir account writes to a folder saved, not sent, and the reply starts no wait; parked, because the workspace does not compile and no test has run Size S. | session | in progress |  | `wip/maildir-says-saved-not-sent` | design/notes/2026-12-15-mvp.md |
| `stop-by-stdin` | A weave asked to stop by closing its standard input on every system, which takes the signal out of Thread Flow; a change of behaviour on Unix, so its own decision, after the move Size S. | session | waiting | `every-system` |  | design/notes/2026-12-17-every-system.md |
| `same-error-text` | Whether Thread Flow makes the text of an error the system gives, which differs by system, the same on every system; it changes what a person reads Size S. | owner | open |  |  | design/notes/2026-12-17-every-system.md |
| `lock-off-network` | The core holds no lock during a network call Size XS. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `walk-through-door` | The walk-through goes through the model door, applies what it gathered, and shrinks Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `secrets-scrubbed` | Thread Flow removes real secrets from any input before keeping it in memory or on disk Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `reply-reading` | A profile's reasoning effort reaches the app's calls, so the Ollama profile's `low` goes out (the chat wire already sends it, `INF-effort`) Size S. | session | done |  | `fix/the-app-sends-low-effort` | specs/05-inference.md |
| `vacuous-checks` | Every check that can report success without having run, an audit note with no fixes Size S. | session | open |  | `work/vacuous` | design/notes/2026-12-21-checks-that-cannot-fail.md |
| `card-maker-finishes-1` | The card maker made against a real model served by Ollama, with the model resolving from the env file and the store fallback (#97), and the three-turn card-maker test running on Ollama (#98 merged) Size S. | session | in progress |  | `fix/the-card-maker-finishes` | design/notes/2026-12-17-local-model.md |
| `card-maker-finishes-2` | Merge the Windows port of the card-maker test (#92) Size S. | session | in progress |  | `fix/the-card-maker-finishes` | design/notes/2026-12-17-local-model.md |
| `card-maker-finishes-3` | Merge the settings-env test (#93) Size XS. | session | in progress |  | `fix/the-card-maker-finishes` | design/notes/2026-12-17-local-model.md |
| `first-design-loop-1` | A person enters a provider's key in the app, and the app keeps it in the keychain (mvp piece 1) Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `first-design-loop-2` | A weave's commands ask the model door (mvp piece 2) Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `first-design-loop-3` | Thread Flow gives a weave it starts what its commands need, the door's address and token, a data folder, and a `PATH` with their tools (mvp piece 3) Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `first-design-loop-4` | A finished issue becomes work for a character, whole (mvp piece 4) Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `first-design-loop-5` | A person sees the change before accepting it (mvp piece 5) Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `first-design-loop-6` | Accepting works for a folder a person just added (mvp piece 6) Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `first-design-loop-7` | A character's own commit is not taken for a merge (mvp piece 7) Size S. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `local-model-1` | The real design-loop run on the local model (task `T9` of the local-model note) Size S. | session | in progress |  |  | design/notes/2026-12-17-local-model.md |
| `local-model-2` | The app reads the model's own context length and says so when the length falls short (task `A7` of design/notes/2026-12-21-driving-the-app.md) Size S. | session | in progress |  |  | design/notes/2026-12-21-driving-the-app.md |
| `builtin-design-loop-1` | The design-loop weave ships as a builtin (`WEAVE-builtin`, #96), vendored under `weaves/design-loop/` and laid out under the data folder at start Size S. | session | in progress |  |  | weaves/design-loop/notes/2026-12-21-builtin-design-loop.md |
| `builtin-design-loop-2` | The start looks for the tools the commands need and says so on the weave's row Size S. | session | in progress |  |  | weaves/design-loop/notes/2026-12-21-builtin-design-loop.md |
| `builtin-design-loop-3` | Whether a person's edit to a command survives a restart Size S. | session | in progress |  |  | weaves/design-loop/notes/2026-12-21-builtin-design-loop.md |
| `builtin-design-loop-4` | A second builtin needs its own line in the spec Size XS. | session | in progress |  |  | weaves/design-loop/notes/2026-12-21-builtin-design-loop.md |
| `sandbox-windows-1` | The script sandbox on Windows, the environment the server keeps for a script (`SystemRoot`, `LOCALAPPDATA`) Size S. | session | open |  |  | design/notes/2026-12-17-every-system.md |
| `sandbox-windows-2` | The script sandbox on Windows, the home denied, which the runtime writes as a slow inherited deny entry Size S. | session | open |  |  | design/notes/2026-12-17-every-system.md |
| `sandbox-windows-3` | The script sandbox on Windows, Node's folder, which `prefix_of` takes two levels up Size S. | session | open |  |  | design/notes/2026-12-17-every-system.md |
| `weave-settings-1` | Thread Flow gives a weave its settings, names and values a person typed or secrets from the key store, and starts a `stol` with only what it needs, the token, and those Size S. | session | in progress |  | `work/a-weave-is-given-its-settings` | design/notes/2026-12-15-mvp.md |
| `weave-settings-2` | The program fills in the model's address and name Size S. | session | in progress |  | `work/a-weave-is-given-its-settings` | design/notes/2026-12-15-mvp.md |
| `weave-settings-3` | The Settings form for a weave's settings Size S. | session | in progress |  | `work/a-weave-is-given-its-settings` | design/notes/2026-12-15-mvp.md |
| `weave-tells-1` | `stol` tells Thread Flow, with no timer Size XS. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `weave-tells-2` | The screen of one weave goes Size XS. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `weave-tells-3` | Thread Flow notices a weave that dies Size XS. | session | open |  |  | design/notes/2026-12-15-mvp.md |
| `character-knows-here-1` | Each run tells a character what it may do on this device and what it may not (item 2 of the note) Size S. | session | in progress |  | `work/character-knows-here` | design/notes/2026-12-17-a-character-knows-itself.md |
| `character-knows-here-2` | Each run tells a character today's date (item 3 of the note) Size S. | session | in progress |  | `work/character-knows-here` | design/notes/2026-12-17-a-character-knows-itself.md |
| `character-knows-here-3` | Each run tells a character that "I don't know" is an answer (item 6 of the note) Size S. | session | in progress |  | `work/character-knows-here` | design/notes/2026-12-17-a-character-knows-itself.md |
| `working-memory-i1` | Decision 0030's types, `Allocator`, `estimate`, and `lay_out`, with tests of order and estimate, in `crates/domain/src/room.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-c1` | The memory entry type in the session, with its reader, in `crates/service/src/sessions.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-q1` | The job character's template, its prompt, and its purpose Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-r1` | The rubric's three conversations and its grader, in `crates/testkit` Size S. | session | done |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-i2` | `Shares` as the first allocator, with `shares()` and its numbers moved into it Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-i3` | `Contributor` and `Turn`, with `contributors/` and one empty file for each contributor of the next wave Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-c2` | The summary entry type in the session, with its reader, in `crates/service/src/sessions.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-q3` | The query job's instructions and its schema Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-k1` | The rules contributor, the told lines, the rules, the character's prompt, and the tools as `must` pieces, in `contributors/rules.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-k2` | The world contributor, what is off and today's date as a `Turn` piece, in `contributors/world.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-k3` | The knowledge contributor, a push search over the app's words, in `contributors/knowledge.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-k4` | The card contributor, the card's facts and its memory read again at its pointers, in `contributors/card.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-k5` | The summary contributor, the newest summary as one piece, in `contributors/summary.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-q2` | The summary job's instructions and its schema Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-w1` | The core answers for context through the contributors, `Shares` and `lay_out`, in `crates/service/src/core.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-p1` | The view of a fill, each piece's label, origin, tokens, choice, and reason, in `crates/protocol` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-c6` | Push fills the card's memory, once per thing the person says, in `contributors/knowledge.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-w2` | The host loop stops subtracting the instructions and the tools from the room, in `crates/server/src/inner/ours.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-e1` | The card's screen shows what went in and why, its summary, and its memory, in `app/screens` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-c7` | A turn's end starts the summary job every N turns, in `crates/service/src/core.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-c8` | The query job's findings land in the card's memory, in `crates/service/src/sessions.rs` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-c9` | Rebuild the summary from the session Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-e2` | The "Forget these" action for a card's memory, in `app/screens` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `working-memory-r2` | The rubric run, the whole session first and then the pieces with the summary, in `crates/testkit` Size S. | session | in progress |  | `docs/what-fills-a-request` | design/notes/2026-12-18-working-memory.md |
| `weave-proposed-1` | The tool and its permission for a character to propose a weave to add Size S. | session | in progress |  | `work/a-character-proposes-a-weave` | design/notes/2026-12-14-weaves.md |
| `weave-proposed-2` | The core holds the proposal, and the person says yes or no Size S. | session | in progress |  | `work/a-character-proposes-a-weave` | design/notes/2026-12-14-weaves.md |
| `job-asks-a-character-1` | The door takes the model from the job (`DOOR-job`) Size S. | session | open |  |  | specs/13-model-door.md |
| `job-asks-a-character-2` | The job character `keeper`, its own prompt, and its purpose, on the model on this device the characters run on (`CHAR-job`) Size S. | session | open |  |  | specs/13-model-door.md |
| `job-asks-a-character-3` | The first caller of a job passes the job character's model, or the one the job names Size S. | session | open |  |  | specs/13-model-door.md |
| `app-tests-a1` | Verify what the tape already holds for a story, or name the gap, with no code Size XS. | session | done |  | `work/app-tests` | design/notes/2026-12-21-driving-the-app.md |
| `app-tests-a2` | The app-level fixture in `crates/testkit` starts the hub and hands back the client, the token, and readers for the log, the trace, and the tape Size S. | session | done |  | `work/app-tests` | design/notes/2026-12-21-driving-the-app.md |
| `app-tests-a3` | The app records its own model boundary (`--record-context DIR`) Size S. | session | done |  | `work/app-tests` | design/notes/2026-12-21-driving-the-app.md |
| `app-tests-a4` | The story reader, `cargo xtask story <tape> [--json]` Size S. | session | done |  | `work/app-tests` | design/notes/2026-12-21-driving-the-app.md |
| `app-tests-a5` | The spine of the design-loop story, as a test Size XS. | session | open |  | `work/app-tests` | design/notes/2026-12-21-driving-the-app.md |
| `app-tests-a6` | The two tiers, for the whole suite Size S. | session | open |  | `work/app-tests` | design/notes/2026-12-21-driving-the-app.md |
| `app-tests-a8` | The weave port on the tape Size S. | session | in progress |  | `work/app-tests` | design/notes/2026-12-21-driving-the-app.md |
| `app-tests-a9` | Measure the suite, so the split follows data and not feeling Size XS. | session | open |  | `work/app-tests` | design/notes/2026-12-21-driving-the-app.md |
| `first-target-b1` | The checks, written once and aimed at a folder, and the known good page Size XS. | session | open |  | `work/direction` | design/notes/2026-12-21-what-to-build-first.md |
| `first-target-b2` | The known bad page, and the checks that catch it Size XS. | session | open |  | `work/direction` | design/notes/2026-12-21-what-to-build-first.md |
| `first-target-b3` | The first run of the loop at the small target Size S. | session | open | `app-tests-a5` (the spine, for B3) | `work/direction` | design/notes/2026-12-21-what-to-build-first.md |
| `tree-A1` | Design the accept's refusal with no tree, in a new decision and the `GATE-fresh` line of `specs/03-service.md` Size S. | session | done |  | `work/accept-no-tree` | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-A2` | Remove the core's tree policy (`folder_for`, `open_place`, `start_with`, `land_through_merge`, `audit_folder`) from `crates/service/src/core.rs` Size S. One file, and its functions call each other, so it stays one issue. | session | in progress | `tree-A1` | `work/tree-A2` | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-A3a` | The Settings folder operations leave `crates/service/src/settings.rs` Size XS. | session | open |  |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-A3b` | The adapter stops following the folder registry in `crates/server/src/run.rs` Size XS. | session | open |  |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-A3c` | The folder registry leaves `crates/service/src/resources.rs` Size S. | session | open | `tree-A2`, `tree-A3a`, `tree-A3b`, `tree-B2a` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B1` | `Kind::Folder` leaves `crates/domain/src/resource.rs` Size XS. | session | open | `tree-A3c` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B2a` | The practice stops asking for a folder in `crates/service/src/practice.rs` Size XS. | session | in progress |  | `work/B2a` | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B2b` | `RequiredKind::Folder` leaves `crates/domain/src/practice.rs` Size XS. | session | open | `tree-B2a` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B3a` | The `folder` field leaves `Gate` and `Merge` in `crates/domain/src/entry.rs` Size XS. | session | open |  |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B3b` | The store stops keeping the folder field in `crates/persistence/src/sqlite.rs` Size XS. | session | open | `tree-B3a` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B3c` | The card view stops reading the folder field in `crates/service/src/cards.rs` Size XS. | session | open | `tree-B3a` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B3d` | The attention view stops reading the folder field in `crates/service/src/attention.rs` Size XS. | session | open | `tree-B3a` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B3e` | The core stops writing the folder field in `crates/service/src/core.rs` Size XS. | session | open | `tree-B3a` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-B4` | `Pointer.folder` leaves the name in `crates/domain/src/evidence.rs` Size S. | session | in progress |  | `work/B4t` | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-C1` | The `FOLD-*` family leaves `specs/06-resources.md` Size S. | session | open | `tree-A3c` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-C2` | The tree-process lines leave `specs/03-service.md` Size S. | session | open | `tree-A1`, `tree-A3c` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-D1a` | The ports crate hands the place seam out under one name in `crates/ports/src/lib.rs` Size S. | session | open | `tree-D1b` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-D1b` | The adapter's aliases leave `crates/server/src/folder.rs` Size XS. | session | in progress |  | `work/D1b2` | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-E1` | The glossary's `folder` row leaves `design/glossary.md` Size XS. | session | in progress | `tree-A3c`, `tree-B1` | `work/E1w` | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-E2` | The folder seam document becomes the place adapter's one name in `design/seams/place.md` Size S. | session | in progress | `tree-D1a` | `work/seam-words` | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-F1` | The R1 check reads `crates/service/src/core.rs` for the tree policy, in a new `crates/xtask/tests/tree.rs` Size S. | session | open | `tree-A2` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-F2` | The R2 check reads `crates/domain/` for a tree, in a new `crates/xtask/tests/domain_tree.rs` Size S. | session | open | `tree-B3a` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-F3` | The R3 check reads `specs/` for `FOLD-*`, `GATE-*`, and `MERGE-*`, in a new `crates/xtask/tests/tree_words.rs` Size S. | session | open | `tree-C1`, `tree-C2` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-F4` | The R4 check confirms `crates/xtask/tests/one_name.rs` still reads the place seam under one name Size XS. | session | open | `tree-D1a` |  | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `tree-A4` | The folder registry's other readers in `crates/service/src/core.rs`, `crates/service/src/settings.rs`, `crates/server/src/folder.rs`, and `crates/server/src/run.rs` Size S. | session | open | `tree-A3c` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-A5` | The protocol's folder operations leave `crates/protocol/src/lib.rs` Size S. One file, so it stays one issue. | session | open | `tree-A3c` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-A6a` | The app's folder screen leaves `app/screens/src/screens/settings.ts` Size S. | session | open | `tree-A5` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-A6b` | The folder screen's generated types leave `app/generated/SettingsOp.ts`, `app/generated/SettingsView.ts`, `app/generated/FolderRow.ts`, and `app/generated/FolderInput.ts` Size S. | session | open | `tree-A6a` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-A6c` | The folder screen's tests stop naming a folder in `app/screens/test/settings.test.ts` and `app/screens/test/views.ts` Size S. | session | open | `tree-A6a` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-B5` | The domain's kind tests stop naming a folder in `crates/domain/tests/resource.rs` Size XS. | session | open | `tree-B1` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-B6` | The practice's kind test stops naming a folder in `crates/domain/tests/practice.rs` and `crates/service/tests/practice.rs` Size XS. | session | open | `tree-B2b` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-B7` | The persistence fixture's gate and merge stop naming a folder in `crates/persistence/tests/common/store.rs` Size XS. | session | open | `tree-B3a` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-B8` | The gate and merge views leave `crates/protocol/src/lib.rs` and their generated types Size S. | session | open | `tree-B3a` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-B9` | The auditor's pointer read stops naming a folder in `crates/service/src/auditor.rs` Size XS. | session | open | `tree-B4` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-B10a` | The service's folder tests stop naming a folder in `crates/service/tests/folders.rs` and `crates/service/tests/folder_settings.rs` Size S. | session | open | `tree-A3c` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-B10b` | The knowledge tests stop naming a folder in `crates/service/tests/knowledge.rs` Size S. | session | open | `tree-A3c` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-B10c` | The remaining service fixtures stop naming a folder, in `crates/service/tests/practice.rs`, `crates/service/tests/design_loop_tape.rs`, `crates/service/tests/common/mod.rs`, and `crates/server/tests/folder.rs` Size S. | session | open | `tree-A3c` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `tree-D2` | The core's `Forge` use leaves `crates/service/src/core.rs` Size XS. | session | open | `tree-D1a` |  | design/notes/2026-12-22-what-the-removals-reach.md |
| `weave-A1a` | The app reads the design-loop weave from its home, not the build, in `crates/server/src/design_loop.rs` Size S. One file, and its `const FILES` and `lay_out` move together, so it stays one issue. | session | done |  | `work/A1` | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-A1b` | The registry passes the weave's home in `crates/server/src/registry.rs` Size XS. | session | done | `weave-A1a` | `work/A1` | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-A1c` | The composition root passes the home in `crates/server/src/run.rs` Size XS. | session | done | `weave-A1b` | `work/A1` | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-A2` | The R1 check reads the workspace's source for `weaves/` and `include_str!`, in a new `crates/xtask/tests/weaves.rs` Size S. | session | open | `weave-A1a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B1a` | The walk tests build a fixture weave in `crates/walk/tests/common/mod.rs` Size XS. | session | done |  | `work/B1` | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B1b` | The walk test's message stops naming the tree in `crates/walk/tests/weave.rs` Size XS. | session | open | `weave-B1a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B2` | The card-maker test builds a fixture in `crates/server/tests/card_maker_tools.rs` Size S. | session | open |  |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B3` | The registry test stops asserting the laid-out file in `crates/server/tests/registry.rs` Size S. | session | open | `weave-A1a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B4a` | The permissions fixture stops naming the tree in `crates/service/tests/permissions.rs` Size XS. | session | open |  |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B4b` | The weave-list fixture stops naming the tree in `crates/service/tests/weave_list.rs` Size XS. | session | open |  |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B4c` | The weave-runs fixture stops naming the tree in `crates/service/tests/weave_runs.rs` Size XS. | session | open |  |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B4d` | The threading fixture stops naming the tree in `crates/server/tests/threading.rs` Size XS. Merged in pull request #193. | session | done |  | `work/weave-B4d` | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-B4e` | The supervisor fixture stops naming the tree in `crates/server/tests/supervisor.rs` Size XS. In review as pull request #192. | session | in review |  | `work/weave-B4e` | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-C1a` | The design loop leaves `weaves/design-loop/**` Size XS. One folder, and a folder is one change, so it stays one issue. | session | open | `weave-A1a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-C1b` | The home points at the weave's repository in `crates/server/src/run.rs` Size XS. | session | open | `weave-A1c` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-C2a` | The walk-through leaves `weaves/walk-through/**` Size XS. | session | open | `weave-B1a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-C2b` | The walk crate's header stops naming the tree in `crates/walk/Cargo.toml` Size XS. | session | open | `weave-C2a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-C2c` | The walk crate's doc stops naming the tree in `crates/walk/src/lib.rs` Size XS. | session | open | `weave-C2a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-C3` | The first target leaves `targets/first-page/**` Size XS. One folder, and a folder is one change, so it stays one issue. | session | open |  |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-D1` | The spec's weave-format lines become questions in `specs/11-weaves.md` Size S. | session | open | `weave-A1a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-D2` | The R2 check reads `specs/` for `WEAVE-runs`, `WEAVE-env`, and `WEAVE-token`, in a new `crates/xtask/tests/weave_words.rs` Size S. | session | open | `weave-D1` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-E1` | The R4 check confirms `crates/xtask/tests/domain_io.rs` holds the domain's no-IO boundary Size XS. | session | open |  |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-E2` | The decision-header rule joins `AGENTS.md` Size XS. | session | open |  |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-F1a` | The character gets the weave's words unparsed in `crates/service/src/weaves.rs` Size S. | session | open | `weave-A1a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `weave-F1b` | The reading stops parsing the document in `crates/service/src/weave_reading.rs` Size S. | session | open | `weave-A1a` |  | design/notes/2026-12-22-moving-the-weaves-out.md |
| `stol-pin` | Pin stol v0.1.0-rc.4, whose build carries `stol new` (pull request #167) Size S. | session | in progress |  | `work/stol-pin` | stol.pin |
| `door-flake` | The door test waits the product's own longest read (pull request #156) Size S. | session | in progress |  | `work/door-flake` | crates/server/tests/door.rs |
| `patience` | Pin the folder's own patience in the attention (pull request #165) Size S. | session | in progress |  | `work/patience` | crates/service/tests/attention.rs |
| `regrain` | Re-cut the two live plans at one file per task (pull request #157) Size S. | session | in progress |  | `work/regrain` | design/notes/2026-12-22-the-tree-leaves-the-app.md |
| `compile-gaps` | The compile-gap audit, what the removals reach (pull request #168) Size S. | session | in progress |  | `work/compile-gaps` | design/notes/2026-12-22-what-the-removals-reach.md |
| `plan-gaps` | The plan's missing tasks, the tasks the removals note adds to the two plans Size S. | session | in progress |  | `work/plan-gaps` | design/notes/2026-12-22-what-the-removals-reach.md |
| `cheap-ci` | The CI change that takes macOS out of the pull-request path, and each leg does only what the change calls for Size S. One workflow file, and its four changes must land in order, so it stays one issue. | session | in progress |  | `work/cheap-ci` | .github/workflows/check.yml |
| `harness-and-cache` | What the business sells and what a shared cache keeps: the harness, the community pool of weaves, and a cache of valid paths and common errors, sold as cheaper agent work; the rules that keep a run's words out of the cache, and the two policies a shared cache changes, folded into `design/architecture.md` section 1 | session | in progress |  | `work/the-harness-and-the-cache` | design/architecture.md |
