# Finding: what makes the design-loop spine test depend on a folder

Status: established. Outcome: **a finding** (the loop genuinely cannot run without a
folder). No code change; this file is the deliverable.

## Setup
- Worktree `D:/hopecurrent/wt/tf-no-folder2`, branch `work/no-folder2` off `origin/main`
  (070dc2c, merge #120).
- The spine test is `crates/server/tests/spine.rs`; its tape is
  `crates/server/tests/spine/design-loop.jsonl`; the recording that writes that tape is
  `crates/service/tests/design_loop_tape.rs`.
- `spine.rs` builds a `Registry` beside the replay (`replay_folder()`), injects it into
  `Settings`, and then **marks the folder path out of the comparison**
  (`outcomes(.., &marks)` replaces both the replay path and the tape path with
  `<folder>`/`<places>`). It also reads the tape's folder out of the settings view
  (`folder_paths()`). So the comparison is weakened and the test deals in folders.

## The question, answered plainly

**The design-loop run genuinely needs a folder.** It is a *code run*: its branch and its
landing are git operations in a folder's place. The card names no folder (the owner is
right: `Task` holds none), but the core picks one for the run through `folder_for`, and
without one the run makes none of the forge calls the tape holds.

### Exactly what holds the folder, file and call

1. `Core::start_with` — `crates/service/src/core.rs:3960`:
   `let at = if changes_files { self.open_place(board, id)? } else { None };`
   A run that may change a file (the card's tools include edit/write, or
   `ChangeFile != Never`) works in its card's **place**, which is a folder's.
2. `Core::open_place` — `core.rs:3777`:
   `let Some(folder) = self.folder_for(board, id) else { return Ok(None); };`
   No folder ⇒ no place ⇒ `forge.open` (core.rs:3791) is never called.
3. `Core::folder_for` — `core.rs:3734`:
   `if folders.is_empty() { return None; }` (core.rs:3741). It reads
   `self.settings.registry`. An empty registry ⇒ `None`.
4. `Core::land` — `core.rs:1165` → `Core::land_through_merge` — `core.rs:1214`:
   `let Some(folder) = self.folder_for(board, id) else { return Err(...) };`
   The person's accept lands a code card by **merging** the sha its gate passed
   (`forge.merge`, core.rs:1292; `forge.forget`, core.rs:1309). This too needs the folder.
5. `Core::settings_view` — `core.rs:3252` lists the registry's folders, so the settings
   view differs when the registry is empty.
6. `Settings::from(&TapedSettings)` — `crates/service/src/tape.rs:153` — sets
   `registry: Registry::default()` (empty). `TapeDeck::play` (tape.rs:1129) uses it, so a
   replay through `TapeDeck::play` has **no folder at all**.
7. `Folder::check` — `crates/service/src/resources.rs:723` — refuses a folder whose
   location is not a directory: `"the folder's location {} is not a folder that exists"`.
   The tape writes the folder's path as the placeholder `/work/repo`, which does not
   exist, so the folder cannot be registered from the tape as it stands.

`card_place` (core.rs:3829, the card view's `branch`/`head`) is **not** what needs the
folder here: in this tape `forge.head` answers `NotFound`, so `card_place` returns `None`
and the card views carry `branch: None`/`head: None` — the same with or without a folder.
The folder is reached by the **run's own wiring** (the place and the merge), not by the
view.

## Evidence (probe, `crates/server/tests/spine_probe.rs`, since removed)

Replaying `design-loop.jsonl` through `TapeDeck::play` with an empty registry:

- tape changes include `forge.open, forge.commit, forge.push, forge.merge, forge.forget`
  (and `runner.start`);
- the empty-registry replay makes **none** of them — its changes stop at `files.append`;
- the settings view also differs (`folders: []` vs the tape's one folder).

So the replay diverges at the doer's settle (turn 10): with no place, the run never
commits, pushes or merges.

Rebuilding the registry from the tape's own settings view also fails: `Folder::new`
refuses `/work/repo` — "the folder's location /work/repo is not a folder that exists".

## Why the tape cannot simply lose the word "folder"

The tape's forge calls are keyed by the folder id — `{"call":"forge.push","args":{"folder":
"repo",...}}`, `forge.head`, `forge.open`, `forge.commit`, `forge.merge`, `forge.forget`,
`forge.diff` — and the settings view holds a `folders` array. Those are the `Folder` port's
own calling convention (`crates/service/src/tape.rs:899-975`). The spine's `branch` step is
`forge.push` and its `landed` step is `forge.merge` (spine.rs:90-91; `crates/xtask/src/
story.rs` reads them the same way). A run with no folder has no place, so it has no
`forge.push` and no `forge.merge` — no branch and no landing. Removing the folder would
change the run, which the task forbids.

## The smallest change that would free the test from building its own folder

Carry the folder definitions on the tape's start and rebuild the registry from them:

- `TapedSettings` (`crates/service/src/tape.rs:115`) gains the folders (the settings view
  already holds each folder's whole definition: id, name, path, branch, gate, scripts,
  placeRoot);
- `From<&TapedSettings> for Settings` (`tape.rs:153`) rebuilds the registry from them,
  taking each folder's location as the tape's **written** path and **not** applying the
  on-disk existence check (`Folder::check`, resources.rs:723) — honest because a replay
  never touches the real folder: the forge port is answered from the tape, and `folder_for`
  only compares paths.

Then `spine.rs` calls `TapeDeck::play(&tape.start, Box::new(store), &tape.turns)` exactly
as `tapes.rs` does — no `replay_folder`, no `folder_paths`, no `<folder>`/`<places>` marks,
because the replay's folder path then equals the tape's.

This frees the **test** of folders. It cannot make the word "folder" absent from the
**tape**, because the run is a code run (see above). That is the honest limit.

## Acceptance

Run on this desk (Windows), worktree `D:/hopecurrent/wt/tf-no-folder2`, branch
`work/no-folder2` = `origin/main` + this file only (`git diff origin/main --stat` is empty;
`git status` shows only `FINDING.md`). Nothing else changed, so the results are main's.

**`cargo xtask test server service testkit`** — no worse than main:

- `service`: all pass; `testkit`: all pass.
- `server`: fails only on the known desk failures:
  - `disk` (4) and `files_contract` (7): `Os { code: 1314, kind: Uncategorized, message:
    "A required privilege is not held by the client." }` — the symlink failure.
  - `runner` (9): `ncrypto::CSPRNG` on Node v24.20.
  - `accept` (1): `fold_place_work_in_a_folder_just_added_lands_on_the_persons_accept` —
    the desk's sandbox/Node failure (the gate comes back `red`, expected `green`).
- The spine test itself passes: `the_design_loop_tape_holds_the_eight_spine_steps_in_order`.

**`cargo xtask lint`** — clean:
`lint: clean in what ran; 1 check skipped: app/node_modules; \`cargo xtask setup\` installs
them` (jscpd compared 519 of 623 files, 0 clones; rustfmt/clippy clean). The only skip is
`app/node_modules`, which is not installed in this worktree.

**Fail-then-pass on the eight steps** — confirmed:
- as committed (12-line tape): the spine test passes;
- with the accept turn dropped from the tape (11 lines): the test fails —
  `left: ["said","drafted","ready","weave-started","record-rested","branch"]`
  vs `right: [... ,"landed","accepted"]`;
- tape restored: passes again.
