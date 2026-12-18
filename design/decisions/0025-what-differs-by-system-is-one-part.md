# 0025. What differs by system is one part

- Status: Accepted
- Date: 2026-12-17
- Affects: a new part `crates/system`; server, testkit, xtask, the shell; the repository `stol`
  (its decision 0054)
- Design: `design/notes/2026-12-17-every-system.md`

## Context

Thread Flow was written on macOS. It compiles on Windows because about twenty `#[cfg(unix)]`
blocks in `crates/server/src` each have a second body that does nothing. On Windows a script's
children are not ended, no file is private, a file open to every account is reported as closed,
a process left behind is never found, and a weave is never asked to stop. The callers speak
Unix's words (a signal's name, a mode, a group's id), so no Windows body can be written behind
them. The tests make a program by writing `#!/bin/sh` and a mode, in each file.

The owner, Dec 17: the code becomes independent of the system by refactoring, nothing is added
on the side, and work that can be done side by side is a sign the design is right.

## Decision

1. **A part `system` (`crates/system`, `thread-flow-system`) is the one place that names an
   operating system.** It has a file for Unix and a file for Windows. Outside it no source says
   `cfg(unix)`, `cfg(windows)` or `target_os`, uses `std::os::`, or runs a program from `/bin`.
   The shell keeps `target_os` only for what one system alone has (a Mac's login shell).
2. **The part is named for what its caller needs**, never for how a system does it:

   | it offers | who asks |
   |---|---|
   | a command started so that all it starts ends with it; ended at once; left alone once it ended by itself | server (scripts, weaves), testkit |
   | a running program asked to stop cleanly, by closing its standard input | server (weaves) |
   | the wait until this program is asked to stop | server, shell |
   | a file only this account reads: made so, and whether one is | server (the token, the env file, the log, dumps, tapes) |
   | a process known again: whether it runs, when it started, its command line | server (what an earlier run left behind) |
   | a `PATH` taken apart, and a program found on it | server (the sandbox), xtask |
   | a program a test can run, made from a script's text | testkit |

3. **Each is written for both systems with one signature, and no body does nothing.** A system
   with neither file does not compile.
4. **A weave is asked to stop by closing its standard input**, on every system: `stol` is
   started with `--stop-with-stdin`. No signal's name is left in the server. Killing what did
   not stop is the first row of the table.
5. **What a library does on both systems comes from the library**, read against the spec's
   `decided-library-acceptance-criteria` before it is added.
6. **A test holds point 1**: it reads the workspace's source and fails on a system's name
   outside the part.
7. **The pipeline runs the tests on Windows** beside macOS.

## The lanes

The part's interface is what lets the work go side by side. Each lane owns its files, and no
two lanes write the same one.

| lane | owns | waits on |
|---|---|---|
| system | `crates/system`, and the callers in `crates/server/src` | nothing |
| shell | `app/src-tauri` | nothing; takes the wait-to-stop from `system` when that lands |
| xtask | `crates/xtask` | nothing |
| tests | `crates/testkit`, `crates/*/tests` | system |
| pipeline | `.github`, `stol.pin` | tests; stol's Windows release |

`Cargo.toml` and `Cargo.lock` at the root are changed by more than one lane; the lock is made
again when lanes join.

## Consequences

- `design/seams/` gains `system.md`, and the parts table in `AGENTS.md` gains a row.
- `specs/11-weaves.md` changes where it names a signal (`WEAVE-stop-signal`, `WEAVE-left`).
- A third system is one file of known size.
- Thread Flow cannot borrow stol's module: stol's Rust is offered to no one. The two are
  written apart and say the same things.
