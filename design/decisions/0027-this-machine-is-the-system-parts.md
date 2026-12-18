# 0027. This machine is the system part's, and the shell's subsystem is the one exception

- Status: Accepted
- Date: 2026-12-17
- Amends: 0025, point 1
- Affects: `crates/system` (a module `machine`), `crates/xtask/src/machine.rs`,
  `app/src-tauri/src/main.rs`, the test of decision 0025, point 6

## Context

Decision 0025, point 1, says no source outside the system part names an operating system. Its
test found two places that still did:

- `crates/xtask/src/machine.rs` read `std::env::consts::OS` and `ARCH` to know which machine it
  runs on, so it can pick `stol`'s release for it and its packing, the package manager `setup`
  drives, and the system's name in the run's record.
- `app/src-tauri/src/main.rs` holds `#![cfg_attr(not(debug_assertions), windows_subsystem =
  "windows")]`, so the shell's release build opens no console window on Windows.

One way was an exception for each. For xtask that would leave a second place that reads which
system this is, beside the part, and the part's rule would have two homes.

## Decision

1. **The system part offers this machine.** `thread_flow_system::this_machine()` gives the
   system and the processor this program's build targets, as Rust names them; `Machine::system()`
   gives the system as a value of the part's own type, `System` (`MacOs`, `Linux`, `Windows`),
   or none for a system the workspace does not name. `Machine::system()` is a `const fn`, so a
   constant may ask it.
2. **xtask asks the part and names no system itself.** Its `machine` module keeps only the
   tooling's facts for each `System`: `stol`'s release and packing, a program's filename, the
   package manager, the words for packages left to the person, and the system's name in the run's
   record. A system the part does not name still stops xtask's build, as decision 0025, point 3,
   asks. xtask needs no exception.
3. **The one exception outside the part is the shell's crate-root attribute
   `windows_subsystem`** in `app/src-tauri/src/main.rs`. Rust takes it only at the root of the
   binary's own crate: no other crate can set it for the shell, and it cannot move into the part.
   It names Windows' subsystem and nothing else, and does nothing on other systems.
   `app/src-tauri/src/one_system.rs` keeps what one system alone has in the shell, as decision
   0025, point 1, already says.

## Consequences

- Beside the part itself and the places it already lists, the test of decision 0025, point 6,
  lets through exactly the attribute `windows_subsystem` in `app/src-tauri/src/main.rs`, and
  nothing else in that file; `crates/xtask/src/machine.rs` is not among its exceptions.
- `design/seams/system.md` gains the row "this machine".
- A third system is one more `System` and one arm in each of xtask's `match`es, which the
  compiler lists.
