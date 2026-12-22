# The four mutants PR #129 left alive

Branch `work/loud`, worktree `D:/hopecurrent/wt/tf-loud`. The `full` job runs
`cargo-mutants` over the Rust lines changed since `origin/main`. It reported
four survivors, all on the branch's new `failed_status()`:

    MISSED  crates/system/src/unix.rs:260:5     replace failed_status -> ExitStatus with Default::default()
    MISSED  crates/system/src/unix.rs:261:28    replace << with >> in failed_status
    MISSED  crates/system/src/windows.rs:683:5  replace failed_status -> ExitStatus with Default::default()
    MISSED  crates/system/src/status.rs:16:5    replace failed_status -> ExitStatus with Default::default()

`ExitStatus::default()` reads as success. A mutant that turns the function
that makes a failed launch read as a failure into success is the exact bug
this branch fixes. No test in `thread-flow-system` called `failed_status()`,
so all four survived.

## What a failure is on each system

- **Unix.** A raw status is a *wait status*: its low byte holds the signal and
  its second byte holds the exit code. `1 << 8` is a process that exited with
  code 1.
- **Windows.** A raw status *is* the exit code. `1` is a process that exited
  with code 1.

`crates/system/src/windows.rs` carries `#[cfg(windows)]`, so Linux CI never
compiles the file or its `failed_status`. `cargo-mutants` still generates the
mutant (it mutates source, not compiled code), the mutant compiles to nothing
on Linux, and no test can fail. It survived. No test on Linux can exercise
a function that only exists on Windows, so the computation had to leave the
Windows-only file.

## The fix

`ExitStatus::from_raw` is a per-system trait (`std::os::unix::process::ExitStatusExt`
against `std::os::windows::process::ExitStatusExt`), so Linux cannot build a
Windows-encoded `ExitStatus`. The conversion itself cannot go cross-platform.
What can go cross-platform is the whole of the computation that differs: the
raw status a failure reads as. That now lives in `status.rs` as a pure
function, and `failed_status` became one shared function, which every system
compiles and exercises.

New `crates/system/src/status.rs`:

    /// The raw status a command that could not be launched reads as: `1 << shift`,
    /// a process that exited with code 1, where `shift` is how far the exit code
    /// sits from the low end of the status. Unix shifts by 8 ...; Windows shifts
    /// by 0 ... Pure: it calls no system, so a test answers both shifts on any system.
    pub(crate) fn raw_failure(shift: u32) -> i32 { 1 << shift }

    #[cfg(unix)]    const SHIFT: u32 = 8;
    #[cfg(windows)] const SHIFT: u32 = 0;

    pub fn failed_status() -> ExitStatus {
        #[cfg(unix)]    use std::os::unix::process::ExitStatusExt as _;
        #[cfg(windows)] use std::os::windows::process::ExitStatusExt as _;
        ExitStatus::from_raw(raw_failure(SHIFT) as _)
    }

`failed_status` no longer lives in `unix.rs` or `windows.rs`, and both files
now match `origin/main`. The four reported mutants gave way to the same
mutants on the shared code, and every one now runs on any system.

## The tests that catch them

Two tests in `status.rs`, both run on any system (`cargo test -p
thread-flow-system`):

    #[test]
    fn a_failed_launch_reads_as_code_one_in_either_encoding() {
        // Unix: the low byte is the signal (0), the second byte the code (1).
        assert_eq!(raw_failure(8), 1 << 8);
        // Windows: the status is the exit code itself.
        assert_eq!(raw_failure(0), 1);
    }

    #[test]
    fn a_failed_launch_is_not_a_success() {
        let status = failed_status();
        assert!(!status.success());
        assert_eq!(status.code(), Some(1));
    }

How the tests catch each of the four reported mutants:

- `unix.rs:260` and `status.rs:16` (`failed_status -> Default::default()`):
  `a_failed_launch_is_not_a_success` asserts `!status.success()` and
  `status.code() == Some(1)`. `Default::default()` reads as success, so the
  assert fails. `failed_status` now lives in shared code, so this test runs on
  Linux too.
- `windows.rs:683` (`failed_status -> Default::default()`): the same test,
  now that `failed_status` compiles on Linux. The Windows *value* comes from
  `raw_failure(0) == 1` in the first test.
- `unix.rs:261` (`<<` -> `>>`): the shift now lives in `raw_failure`, and the
  first test pins the value, not merely that it differs. `raw_failure(8)` must
  equal `1 << 8` (256); `1 >> 8` gives 0, which reads as a clean run, so the
  assert fails.

The new mutants `raw_failure -> i32 with 0`, `with 1`, and `with -1` also fall
to the first test: none of them gives `1 << 8` for shift 8.

## Acceptance, run on this desk (Windows)

`cargo xtask check --mutation-only`, the same command the `full` job runs:

    == mutation: cargo-mutants over the Rust lines changed since origin/main
    Found 5 mutants to test
    ok       Unmutated baseline in 24s build + 7s test
    5 mutants tested in 89s: 5 caught
    record: 2026-12-22T04:54:33Z, Windows, commit 0db08df, tree changed, mutation: every mutant caught

0 missed. The five are the four reported mutants on the shared pure part, plus
the `<<`/`>>` shift that moved with it.

`cargo test -p thread-flow-system`:

    unittests src/lib.rs        ok. 3 passed; 0 failed
    tests/asked_to_stop.rs      ok. 2 passed; 0 failed; 1 ignored
    tests/environment.rs        ok. 2 passed; 0 failed
    tests/known.rs              ok. 7 passed; 0 failed
    tests/machine.rs            ok. 3 passed; 0 failed
    tests/name.rs               ok. 1 passed; 0 failed
    tests/one_part.rs           ok. 7 passed; 0 failed
    tests/path.rs               ok. 20 passed; 0 failed; 1 ignored
    tests/private.rs            ok. 14 passed; 0 failed
    tests/runnable.rs           ok. 1 passed; 0 failed
    tests/tree.rs               ok. 7 passed; 0 failed
    tests/unix.rs               ok. 0 passed; 0 failed
    tests/windows.rs            ok. 16 passed; 0 failed
    Doc-tests thread_flow_system ok. 0 passed; 0 failed

`cargo clippy -p thread-flow-system --all-targets -- -D warnings` and `cargo
fmt -p thread-flow-system -- --check` both pass.

## What did not run

- The mutation check ran on this Windows desk, not on Linux CI. On Linux the
  shared `failed_status` and `raw_failure` compile and the two new tests run,
  so the same five mutants fall. The Windows-only file no longer sits in the
  diff, so Linux has nothing left to miss.
- No GitHub workflow job ran.
