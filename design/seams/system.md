# The system seam

**Question.** How does Thread Flow do what differs between operating systems without any part
but one knowing which system it is on?

**Answer.** One part, `system` (`crates/system`, `thread-flow-system`), names an operating
system, and nothing else does. It offers what its callers need, in their words: a command
started as a tree that ends together, the wait until this program is asked to stop, a file only
this account reads, a process known again after a restart, and a program found on the `PATH`.
What is the same on every system is written once, in `src/lib.rs` and the modules beside it.
What differs is in the system's own file, `src/unix.rs` or `src/windows.rs`, which have the same
functions with the same signatures; a system with neither file does not compile. What a library
already does on both systems comes from the library. The workspace forbids `unsafe`, so every
call into a system is a library's.

Decision 0025 makes the part, from the plan in
[`notes/2026-12-17-every-system.md`](../notes/2026-12-17-every-system.md). The requirements it
serves are `WEAVE-stop`, `WEAVE-stop-bound`, `WEAVE-stop-signal` and `WEAVE-left` in
[`specs/11-weaves.md`](../../specs/11-weaves.md), and `PROG-token`, `PROG-env-file`, `LOG-folder`
in [`specs/04-server.md`](../../specs/04-server.md).

## What it offers

| the caller needs | the part's item | Unix does it with | Windows does it with | who asks |
|---|---|---|---|---|
| a command started so that all it starts ends with it; ended at once; left alone once it ended by itself | `Tree::start`, `Tree::end`, `Tree::try_wait`, `Tree::wait` | a process group the program leads, killed as one (`process-wrap`) | a job object the program and all it starts join, ended as one (`process-wrap`) | server: scripts (`runner.rs`), weaves (`supervisor.rs`) |
| a running program asked to stop cleanly | `Tree::ask_to_stop` | its standard input closed | the same | server: weaves |
| the wait until this program is asked to stop | `asked_to_stop` | the interrupt, SIGTERM, SIGHUP (tokio) | Ctrl-C, Ctrl-Break, the console closing, a log-off, a shut-down (tokio) | server (`run.rs`); the shell, later |
| a file only this account reads: made so, and whether one is | `make_private_file`, `make_private_folder`, `is_private`, `how_to_make_private` | mode 0600, a folder 0700, `chmod 600` | a protected access list with one entry, this account's full control (`clack-private-fs`), `icacls` | server: the token, the env file, the log, dumps, tapes |
| a process known again: whether it runs, when it started, its command line; ended with all it started | `known`, `Known::started`, `Known::command_line`, `Known::end` | the process table (`sysinfo`); its process group killed (`nix`) | the process table (`sysinfo`); it and each process whose parent chain leads to it ended (`sysinfo`) | server: what an earlier run left (`leftover.rs`) |
| a `PATH` taken apart and a program found on it | `find_program` | the standard library's `split_paths`; the name as given | the same; the name with each ending `PATHEXT` names, unless it has one | server: the sandbox's Node and shell |

A program a test can run, made from a script's text, is the next row: the test kit asks for it,
and it goes in this part as one more module and one more function in each system's file.

## Where the systems differ

Each of these is what the system does, not a gap; a caller that must not depend on one says so.

- **A process that ended by itself.** On both systems the tree's program alone is waited for, and
  once it has ended nothing is ended for it. What it left running stays. On Windows the job
  object's handle closes when the tree is dropped, and the processes in it go on.
- **A folder open to others.** On Unix `make_private_folder` narrows a folder that is there to
  0700. On Windows the access list of a folder that is there is only read: one open to others is
  refused with the `icacls` line that closes it, since no library that passes the checks below
  can narrow one. Missing folders above it are made private on Windows; on Unix they get the
  process's own mode.
- **What counts as private on Windows.** Exactly one entry, full control for this account, and
  the account as owner. A file reached through a link in its folders is refused as not private.
  Administrators and the system's own account are not counted on either system: no system keeps a
  file from them.
- **Being asked to stop.** Windows ends a program a few seconds after the console closes, a log-off,
  or a shut-down, whatever it is doing; the weaves then stop because their standard input closed.
- **A process an earlier run left.** On Unix its process group is killed. On Windows the job went
  with the run that made it, so its descendants are found by their parents' ids, counting only a
  process that started no earlier than its parent.
- **A program on the `PATH`.** Windows runs a file named with an ending; a name without one is
  found under each ending in `PATHEXT`, as its own shell does.

## Invariants

1. **No source outside this part names a system** (decision 0025, point 1). No `cfg(unix)`,
   `cfg(windows)` or `target_os`, no `std::os::`, no program run from `/bin`, outside
   `crates/system`; the shell keeps `target_os` for what one system alone has. No check holds it
   yet; the tests lane adds the test of point 6, which reads the workspace's source.
2. **Each thing is written for every system with one signature, and no body does nothing.** A
   system with neither file stops at `compile_error!` in `src/lib.rs`.
3. **Nothing is ended in the name of an id given away.** `Tree::end` does nothing once the program
   has ended by itself; `Known::end` is called only on a process just shown to be the one noted
   (`WEAVE-left`).
4. **A private file is private from the moment it exists.** `make_private_file` makes the file
   with its rights, never narrows them after a write, and never takes over a file already there.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a system with no file | `compile_error!` in `src/lib.rs` |
| a caller that says signal, group, mode or handle | the part's items are named for the need; none takes a signal or a mode |
| a kill sent to an id the system gave to another process | `Tree::end` checks the program has not ended; `Known` is read again before each look |
| a private file that was open for a moment | made with its rights in one call, by the system or by `clack-private-fs` |
| an ask to stop with nothing to close | `Tree::ask_to_stop` answers `Unsupported` when the command gave no pipe |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| the system refuses to end a tree | `Tree::end`'s error, which the supervisor and the runner write in their notes |
| a process cannot be known | `known` answers none, and the note is taken as not the process's (`WEAVE-left`) |
| a folder is open to others and cannot be closed | `make_private_folder`'s error names the folder and the line that closes it |
| no request to stop can be heard | `asked_to_stop`'s error; the server does not start |

None of these has a test yet: the part's tests are the tests lane's, after this one.

## Non-goals

- No policy. The part ends, asks, makes and finds; the server decides when.
- No second way to do one thing on one system. Where the two systems can share a way, they do:
  the ask to stop is the closed standard input on both.
- No `unsafe`. A thing no library offers safely is a question for the owner, never a block of
  `unsafe` here.

## Dependencies

Each library was checked on 2026-12-17 against crates.io and OSV (`decided-library-acceptance-criteria`).

| library | what it does here | version | license | last release | use | warning |
|---|---|---|---|---|---|---|
| `process-wrap` | the tree: a process group on Unix, a job object on Windows | 11.1.0 | Apache-2.0 OR MIT | 2026-12-09 | 35.6 million downloads | none |
| `sysinfo` | the process table: whether a process runs, its start, its command line, its parent | 0.40.5 | MIT | 2026-11-30 | 277 million downloads | a version that starts at 0 |
| `nix` | Unix: the kill of a process group known again | 0.32.0 | MIT | 2026-11-17 | 1.1 billion downloads | a version that starts at 0 |
| `clack-private-fs` | Windows: a file or folder made with one access entry, and read back | 1.0.0 | MIT | 2026-09-17 | 25,000 downloads | one maintainer; little use; it cannot narrow an existing access list |
| `tokio` | the requests to stop, on both systems | as the workspace | MIT | as the workspace | as the workspace | none |

None has a known vulnerability in OSV for its version, and none sends anything anywhere.
`windows-acl` and `windows-permissions` are the most used libraries for access lists, but neither
has had a release since 2021, so they fail the check of a release in the last year; `clack-private-fs`
is the most used of those that pass.

## Checks

| check | what it holds |
|---|---|
| `cargo check -p thread-flow-system -p thread-flow-server` | each system's file has every function the part calls, with its signature |
| `cargo clippy -p thread-flow-system -p thread-flow-server -- -D warnings` | the workspace's lints, `unsafe_code` forbidden among them |

The part's own tests, and the test that no source outside it names a system, come with the tests
lane. A Unix build is proven by the pipeline, not on a Windows desk.
