# B4. The fixtures stop naming the tree

Plan: `design/notes/2026-12-22-moving-the-weaves-out.md` (pull request #139), task B4.
Branch `work/B4`, worktree `D:/hopecurrent/wt/tf-B4`, from `origin/main`.

## What the task is

Every test fixture path under `crates/` must resolve to something the test builds, or to a
temporary folder, and never to the repository's own `weaves/` folder. The five files B4 names use
`weaves/` as a folder name under a scratch folder. Each names a folder outside the tree, yet the
literal string `weaves/` still trips rule R1 (nothing under `crates/` names `weaves/`), and every
such path is a hand that holds the tree in place.

## What changed

The fixture folder segment `weaves` becomes `woven` in every fixture path. The paths already
resolved to a scratch folder (a device root, or the tests' own `/work` folder). Only the folder's
name changes, so what each test proves stays the same.

| file | fixture now resolves to |
|---|---|
| `crates/service/tests/permissions.rs` | `woven/loop.stol.json` (the add-weave summary's file) |
| `crates/service/tests/weave_list.rs` | `woven/a.json` (the relative path a fault keeps) |
| `crates/service/tests/weave_runs.rs` | `woven/shore.stol.json`, `woven/absent.stol.json`, `woven/torn.stol.json`, `woven/shore.json`, `woven/sh\nore.stol.json` (all put into the fake files port by the test) |
| `crates/server/tests/threading.rs` | `woven/design loop.stol.json`, `woven/a "b" \ c.json`, `woven/a.json`, `woven/a` (arbitrary absolute and relative paths the test hands to `threading::of`) |
| `crates/server/tests/supervisor.rs` | `woven/design-loop.stol.json` (the run's weave path) |

## Left, and why

`crates/server/tests/supervisor.rs:867` still names `weaves/`:

    threading: PathBuf::from("/data/weaves/design-loop/threading.json"),

That path is no fixture. It names the app's own data layout, `DATA/weaves/ID/threading.json`,
produced by `Start::of` through `threading::path` and pinned by the app's own
`pub const FOLDER: &str = "weaves"` (`crates/server/src/threading.rs:25`). Removing the literal
would mean renaming the app's data folder (production code, not one of B4's five files) or
replacing the expected value with a call to `threading::path`, which would change what the test
proves. Neither belongs to B4, so it stays and the report names it here.

## Acceptance

### Files changed

- `crates/service/tests/permissions.rs`: `woven/loop.stol.json`
- `crates/service/tests/weave_list.rs`: `woven/a.json`
- `crates/service/tests/weave_runs.rs`: `woven/…`
- `crates/server/tests/threading.rs`: `woven/…`
- `crates/server/tests/supervisor.rs`: `woven/design-loop.stol.json` (line 867 left, see the preceding section)

### Test summaries, before, and after

| test file | before | after |
|---|---|---|
| `crates/service/tests/permissions.rs` | 260 passed; 0 failed | 260 passed; 0 failed |
| `crates/service/tests/weave_list.rs` | 19 passed; 0 failed | 19 passed; 0 failed |
| `crates/service/tests/weave_runs.rs` | 30 passed; 0 failed | 30 passed; 0 failed |
| `crates/server/tests/threading.rs` | 31 passed; 0 failed | 31 passed; 0 failed |
| `crates/server/tests/supervisor.rs` | 68 passed; 0 failed | 68 passed; 0 failed |

The `thread-flow-server` `accept.rs` test fails before and after for an unrelated reason: this desk
has no sandbox runtime under `app/node_modules`. B4 does not touch it.

### `grep -rn "weaves/" --include='*.rs' crates/ | wc -l`

- before: 68
- after: 47

The 21 removed are the fixture paths in the five B4 files. The one left in those files is
`supervisor.rs:867`, the app's own data layout (see the preceding section). The other 46 are the
app's own layout in `src/` and the fixtures of tasks A1, B1, B2, B3, and C2, which are not B4's
files.
