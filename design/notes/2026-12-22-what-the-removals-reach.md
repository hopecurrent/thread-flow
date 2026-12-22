# What the removals reach

Date: 2026-12-22

The two notes of this date order the tree out of the app and the weaves out of the tree. Each task
names the file it changes, and the compiler enforces more than a task's file list holds. Task B4 of
the tree note removed the `folder` field from `Pointer`, and three readers of that field stood in
other crates that no task named. This note finds the rest before a build does.

The search covers `crates/` and `app/`, the two places a build reads. A reader is a site that names
a removed symbol and sits outside the file the removing task lists. A row leaves out the removing
task's own file, and a site inside a function the removing task takes whole.

## The tree note's removals

| Symbol | Removed by | Readers elsewhere |
| --- | --- | --- |
| `Core::folder_for`, `open_place`, `start_with`, `land_through_merge`, `audit_folder` | A2 | none. Each is a private function, and every caller sits in `crates/service/src/core.rs`, the file A2 owns. |
| `Registry::folders`, `folder`, `folder_named`, `add_folder`, `remove_folder`, `update_folder`, `remove_unused_folder`, `remove_folder_when_unused` | A3 | `crates/service/src/settings.rs:215`, `:222`; `crates/service/src/core.rs:1835`, `:5684`; `crates/server/src/run.rs:905`; `crates/server/src/folder.rs:203`; `crates/server/tests/folder.rs:513`, `:542`; `crates/service/tests/folders.rs:90`, `:201`, `:203`, `:207`, `:218`, `:219`, `:233`, `:249`, `:259`, `:272`, `:283`, `:284`, `:292`, `:293`; `crates/service/tests/knowledge.rs:52`, `:53`, `:85`, `:235`; `crates/service/tests/folder_settings.rs:88`; `crates/service/tests/practice.rs:67`; `crates/service/tests/design_loop_tape.rs:85`; `crates/service/tests/common/mod.rs:618` |
| `SettingsOp::AddFolder`, `SettingsOp::RemoveFolder` | A3 | `crates/protocol/src/lib.rs:656`, `:661`; `crates/service/src/core.rs:3206`; `crates/service/tests/folder_settings.rs:97`, `:101`; `app/generated/SettingsOp.ts:90` |
| `Kind::Folder` | B1 | `crates/domain/tests/resource.rs:19`, `:20`; `crates/service/tests/folders.rs:60`, `:74`, `:75`, `:191`, `:220`, `:236`, `:296`; `crates/service/tests/folder_settings.rs:92` |
| `RequiredKind::Folder` | B2 | `crates/domain/tests/practice.rs:445`; `crates/service/tests/practice.rs:124` |
| `Change::Gate.folder`, `Change::Merge.folder` | B3 | `crates/persistence/tests/common/store.rs:361`, `:372`, `:383`; `crates/service/src/core.rs:1992` |
| `Pointer.folder` | B4 | `crates/domain/tests/evidence.rs:49`, `:50`; `crates/service/src/auditor.rs:158`, `:160`; `crates/service/src/core.rs:3749`, `:3789` |
| `Folders`, `Forge`, `Places`, `FolderPort` | D1 | `crates/service/src/core.rs:49`, `:255`, `:274` (`Forge`). The other three have no reader. |

The `folders` field of `Registry` at `crates/service/src/resources.rs:1517` is private, so only its
own file reads it. The `SettingsView.folders` line at `crates/protocol/src/lib.rs:957` and the app
screen that draws it are the wire's copy of that list, and they belong to A3's removal as well.

## The weave note's removals

| Symbol | Removed by | Readers elsewhere |
| --- | --- | --- |
| `weaves/design-loop/**` | C1 | `crates/server/tests/registry.rs:450` (B3 owns it). The 33 `include_str!` calls at `crates/server/src/design_loop.rs:52` to `:180` sit in C1's own file. |
| `weaves/walk-through/**` | C2 | `crates/walk/tests/common/mod.rs:302` (B1); `crates/walk/tests/weave.rs:204` (B1); `crates/server/tests/card_maker_tools.rs:573` (B2). |
| `targets/first-page/**` | C3 | none under `crates/` or `app/`. |
| `WEAVE-builtin` | C1 | `crates/server/src/registry.rs:192`; `crates/service/src/resources.rs:2414`, `:2429`; `crates/server/src/design_loop.rs:4`, `:218`. Each names the id in a comment, so a build holds. |
| `WEAVE-runs`, `WEAVE-env`, `WEAVE-token` | D1 | many comments under `crates/`; the R2 check reads `specs/` alone. |

Every reader of a removed path already sits in a task. The weave note needs no new task.

## The tasks to add

Each task names the file it changes, the readers it takes, and the task it depends on. A task is one
change, one sitting, one reviewable diff, so a task takes one file where it can.

### Lane A, the core stops holding a tree

- **A4. The folder registry's other readers in the service and the server.** Files:
  `crates/service/src/core.rs:1835`, `:1992`, `:3206`, `:5684`; `crates/service/src/settings.rs:215`,
  `:222`; `crates/server/src/folder.rs:203`; `crates/server/src/run.rs:905`. Depends on A3. Size S.
- **A5. The protocol's folder operations leave.** File: `crates/protocol/src/lib.rs:555`, `:656`,
  `:661`, `:918`, `:957`. Depends on A3. Size M.
- **A6. The app's folder screen leaves.** Files: `app/screens/src/screens/settings.ts:799`, `:801`,
  `:806`; `app/generated/SettingsOp.ts:90`; `app/generated/SettingsView.ts:44`;
  `app/generated/FolderRow.ts`; `app/generated/FolderInput.ts`; `app/screens/test/settings.test.ts:660`;
  `app/screens/test/views.ts:465`. Depends on A5. Size M.

### Lane B, the domain holds no tree

- **B5. The domain's kind tests.** File: `crates/domain/tests/resource.rs:19`, `:20`. Depends on B1.
  Size XS.
- **B6. The practice's kind test.** Files: `crates/domain/tests/practice.rs:445`;
  `crates/service/tests/practice.rs:124`. Depends on B2. Size XS.
- **B7. The persistence fixture's gate and merge.** File: `crates/persistence/tests/common/store.rs:361`,
  `:372`, `:383`. Depends on B3. Size XS.
- **B8. The gate and merge views leave.** Files: `crates/protocol/src/lib.rs:1719`, `:1892`;
  `app/generated/GateView.ts`; `app/generated/MergeView.ts`; `app/screens/test/card-change.test.ts:30`.
  Depends on B3. Size S.
- **B9. The auditor's pointer read.** File: `crates/service/src/auditor.rs:158`, `:160`. Depends on B4.
  Size XS.
- **B10. The service's folder tests.** Files: `crates/service/tests/folders.rs`;
  `crates/service/tests/knowledge.rs:52`, `:53`, `:85`, `:235`;
  `crates/service/tests/folder_settings.rs:88`, `:97`, `:101`; `crates/service/tests/practice.rs:67`;
  `crates/service/tests/design_loop_tape.rs:85`; `crates/service/tests/common/mod.rs:618`;
  `crates/server/tests/folder.rs:513`, `:542`. Depends on A3. Size M.

### Lane D, one adapter, one name

- **D2. The core's `Forge` use.** File: `crates/service/src/core.rs:49`, `:255`, `:274`. Depends on
  D1. Size XS.

## Checked, with no readers

The search is complete rather than short. These symbols and sites came back clean.

- The five private functions A2 takes. No crate outside `crates/service` names them. The `start_with`
  at `crates/server/tests/supervisor.rs:561` is a local test helper, not the method.
- The `folders` field of `Registry`. The field stays private, and `Registry::folders` is its only reader.
- `Folders`, `Places`, and `FolderPort`, the three ports aliases D1 drops. No crate names them. The
  `use thread_flow_ports::Folder as FolderPort` at `crates/service/tests/gate_merge.rs:15` and
  `crates/service/tests/forge_flow.rs:16` imports `Folder` under a local name, so it reads neither.
- `Kind::Folder` in `crates/system/src/windows.rs:309` to `:488`. That `Kind` is the system's own
  file-or-folder kind, not the domain's resource kind.
- `Pointer` in `crates/service/src/card_memory.rs:54` and `crates/service/tests/card_memory.rs:28`.
  That `Pointer` carries a knowledge base and lines, not the domain's file pointer.
- `Hit.folder` and `FolderRev` under `crates/ports/src/knowledge.rs` and `crates/persistence/`. The
  knowledge sense of a folder stays, by decision 0032.
- `weaves/loop.stol.json` at `crates/server/tests/card_maker_tools.rs:389`, `:400`. A scratch path in
  a fixture, not the tree.
- `DATA/weaves/ID/` at `crates/server/src/leftover.rs:9`, `crates/server/src/supervisor.rs:683`, and
  `crates/server/src/threading.rs:129`, `:136`, `:143`. The runtime layout under the data folder, not
  the repository tree. The R1 check must tell the two apart.
- `/srv/weaves/mill.stol.json` at `app/screens/test/settings.test.ts:670`, `:682` and in the rendered
  fixtures. A fixture path, not the tree.
- `targets/first-page`. No source under `crates/` or `app/` names it.

## Where each new task belongs

The tree note's lanes take each task named here. A4, A5, and A6 join Lane A, after A3. B5 to B10 join
Lane B. D2 joins Lane D, after D1. The weave note takes none.

Three files now sit in more than one task, and the order below keeps the re-cut true.

- `crates/service/src/core.rs` sits in A2, A4, B3, and D2. A2 goes first, then A4, then B3, then D2.
- `crates/protocol/src/lib.rs` sits in A5 and B8. A5 goes first: it removes the folder operations,
  and B8 then removes the gate and merge views that remain.
- `crates/service/src/settings.rs` sits in A3 and A4. A3 goes first.
