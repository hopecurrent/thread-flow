# Fixing PR #129's two Linux failures

Branch `work/loud`, worktree `D:/hopecurrent/wt/tf-loud`. Both failures are this
branch's own change meeting the repo's own meta-tests.

## Failure 1 — `thread-flow-system::one_part no_source_outside_the_part_names_a_system`

The branch added `failed_status()` to `crates/xtask/src/check.rs` (finding 7: a
command that cannot be launched must not read as success). It was written with
`#[cfg(unix)]` / `#[cfg(windows)]` and `std::os::unix` / `std::os::windows`,
naming systems outside `crates/system`, which decision 0025 forbids.

Fix: route it through the system part (do not weaken the test).
- new `crates/system/src/status.rs`: public `failed_status()`
- `crates/system/src/unix.rs` + `windows.rs`: `pub(crate) fn failed_status()`
- `crates/system/src/lib.rs`: `mod status;` + `pub use`
- `crates/xtask/src/check.rs`: drop the local copy, call
  `thread_flow_system::failed_status()`; the unit test calls it too.

Fail then pass, on this desk:
- fail (branch as-is): `6 places outside crates/system name a system:` —
  `crates/xtask/src/check.rs:551: a configuration of \`unix\``, `:553: the module
  \`std::os\``, `:553: the module \`unix\``, `:557: a configuration of \`windows\``,
  `:559: the module \`std::os\``, `:559: the module \`windows\``.
- pass (fixed): `test no_source_outside_the_part_names_a_system ... ok`.

## Failure 2 — `xtask::plans each_plan_reads_as_kept`

`said_by(&LINES)` runs each plan and snapshots its text and exit code. The
`fly` line (an unknown command) prints `USAGE`, and the branch widened `USAGE`
in `crates/xtask/src/main.rs` to add `[--mutation-only] [--allow-skip TOOL]...`.
So the plan's output text changed for a legitimate reason.

Fix: update the snapshot (one line). No plan runs `check`, so no plan's exit
code changed; this is not the loudness catching a real skip.

The snapshot diff, exactly:

```
 $ cargo xtask fly
-usage: cargo xtask build|test|lint|setup [--check]|check [--fast]|live|app|stol|migrate|knowledge|questions|keep-dump|keep-tape|story|release ...
+usage: cargo xtask build|test|lint|setup [--check]|check [--fast] [--mutation-only] [--allow-skip TOOL]...|live|app|stol|migrate|knowledge|questions|keep-dump|keep-tape|story|release ...
 [exit 2]
```

The `fly` plan's exit code is still 2. Nothing else in the snapshot changed.

## Acceptance

`cargo xtask test system xtask` is not a valid invocation here: `cargo xtask
test` takes build-part names (`packages domain cli server ... shell`), and
`system`/`xtask` are not parts (`xtask: no part named 'system'`). Ran the
equivalent crate tests instead:

    cargo test -p thread-flow-system -p xtask --no-fail-fast

- `thread-flow-system`: all pass, `one_part` among them
  (`no_source_outside_the_part_names_a_system ... ok`).
- `xtask`: passes except four tests that fail on this desk for reasons that are
  not this branch's, and that fail identically on `origin/main` (verified in a
  throwaway worktree of `origin/main`, since removed):
  - `migrate::a_home_with_no_store_migrates_nothing`,
    `migrate::every_data_folder_with_a_store_is_migrated_the_live_one_first`,
    `plans::each_plan_reads_as_kept` — this desk has a real
    `%APPDATA%\thread-flow` store, so the default data folder counts one more
    than the empty Linux CI desk. The branch touches neither `migrate.rs` nor
    `plans.rs`.
  - `plans::each_live_plan_reads_as_kept` — the sandbox runtime is not
    installed on this desk; the test says so before it compares.

So: no worse than main, and the two Linux CI failures are fixed. On Linux CI the
default data folder is empty and the sandbox is installed, so `plans` reads as
kept and `one_part` passes.
