# Mutants and the system part

Date: 2026-12-21

This note records a finding from the mutation check: `cargo-mutants` mutates
source, so a function that only Windows compiles still yields mutants that no
Linux test can catch. It replaces the working record that stood at the
repository's root.

## The finding

The `full` job runs `cargo-mutants` over the Rust lines changed since
`origin/main`. On the branch that added `failed_status()`, it reported four
survivors, all on the new function:

    MISSED  crates/system/src/unix.rs:260:5     replace failed_status -> ExitStatus with Default::default()
    MISSED  crates/system/src/unix.rs:261:28    replace << with >> in failed_status
    MISSED  crates/system/src/windows.rs:683:5  replace failed_status -> ExitStatus with Default::default()
    MISSED  crates/system/src/status.rs:16:5    replace failed_status -> ExitStatus with Default::default()

`ExitStatus::default()` reads as success. A mutant that turns the function
that makes a failed launch read as a failure into success is the exact bug the
branch fixed. No test in `thread-flow-system` called `failed_status()`, so all
four survived.

`crates/system/src/windows.rs` carries `#[cfg(windows)]`, so Linux CI never
compiles the file or its `failed_status`. `cargo-mutants` still generates the
mutant (it mutates source, not compiled code), the mutant compiles to nothing
on Linux, and no test can fail. No test on Linux can exercise a function that
only exists on Windows, so the computation had to leave the Windows-only file.

## What a failure is on each system

- **Unix.** A raw status is a *wait status*: its low byte holds the signal and
  its second byte holds the exit code. `1 << 8` is a process that exited with
  code 1.
- **Windows.** A raw status *is* the exit code. `1` is a process that exited
  with code 1.

## The fix

`ExitStatus::from_raw` is a per-system trait
(`std::os::unix::process::ExitStatusExt` against
`std::os::windows::process::ExitStatusExt`), so Linux cannot build a
Windows-encoded `ExitStatus`. The conversion itself cannot go cross-platform.
What can go cross-platform is the whole of the computation that differs: the
raw status a failure reads as. That now lives in `crates/system/src/status.rs`
as a pure function, and `failed_status` became one shared function, which every
system compiles and exercises.

    pub(crate) fn raw_failure(shift: u32) -> i32 { 1 << shift }

    #[cfg(unix)]    const SHIFT: u32 = 8;
    #[cfg(windows)] const SHIFT: u32 = 0;

Two tests in `status.rs` run on any system: one pins `raw_failure(8) == 1 << 8`
and `raw_failure(0) == 1`, and one asserts `!failed_status().success()` and
`failed_status().code() == Some(1)`. The five mutants on the shared code all
fall (`5 mutants tested: 5 caught`).
