# The system seam

**Question.** How does Thread Flow do what differs between operating systems without any part
but one knowing which system runs it?

**Answer.** One part, `system` (`crates/system`, `thread-flow-system`), names an operating
system, and nothing else does. It offers what its callers need, in their words: a command
started as a tree that ends together, the wait until something asks this program to stop, a file only
this account reads, a process known again after a restart, a program found on the `PATH` and the
name of a program's file, and the folder where a system keeps a person's data of apps.
The part writes what is the same on every system once, in `src/lib.rs` and the modules beside it.
What differs is in the system's own file, `src/unix.rs` or `src/windows.rs`, which have the same
functions with the same signatures; a system with neither file does not compile. What a library
already does on both systems comes from the library. On Windows the part calls Windows' own
interfaces through Microsoft's bindings, `windows-sys`, with no other crate between; those calls
are `unsafe` in Rust, and they all sit in one module, `src/windows/calls.rs`, the one place of
the workspace that allows `unsafe` (decision 0026, and "The one `unsafe` module" below).

Decision 0025 makes the part, from the plan in
[`notes/2026-12-17-every-system.md`](../notes/2026-12-17-every-system.md). The requirements it
serves are `WEAVE-stop`, `WEAVE-stop-bound`, `WEAVE-stop-signal` and `WEAVE-left` in
[`specs/11-weaves.md`](../../specs/11-weaves.md), and `PROG-token`, `PROG-env-file`, `LOG-folder`
in [`specs/04-server.md`](../../specs/04-server.md).

## What it offers

| the caller needs | the part's item | Unix does it with | Windows does it with | who asks |
|---|---|---|---|---|
| a command started so that all it starts ends with it; ended at once, the program itself too; left alone once it ended by itself; no window, and no console shared with this program | `Tree::start`, `Tree::end`, `Tree::try_wait`, `Tree::wait` | a process group the program leads, forced to shut down as one, then the program itself (`process-wrap`) | a job object, named for the program's id and start, that the program and all it starts join and none may leave, ended as one (`CreateJobObjectW`, `AssignProcessToJobObject`, `TerminateJobObject`); the program made suspended with `CREATE_NO_WINDOW` through `process-wrap`'s `CreationFlags`, put in the job, given a handle to it (`DuplicateHandle`), then let run (`process-wrap`'s `resume_process`) | server: scripts (`runner.rs`), weaves (`supervisor.rs`) |
| a running program asked to stop cleanly | `Tree::ask_to_stop` | its standard input closed | the same | server: weaves |
| each request this program gets to stop, and whether the program can still hear requests | `asked_to_stop`, `StopRequests::next`, `Heard` | the interrupt, SIGTERM, SIGHUP (tokio) | Ctrl-C, Ctrl-Break, the console closing; a log-off and a shut-down where Windows passes them (tokio) | server (`run.rs`); the shell |
| a file or folder only this account reads: made so, opened only when private, and whether one is, with why not | `make_private_file`, `make_private_folder`, `make_new_private_folder`, `open_private_file`, `is_private`, `NotPrivate` | mode 0600, folders 0700 as the part makes them, `chmod 600` | a protected access list with one entry, this account's full control, set in the call that makes the file or folder (`CreateFileW`, `CreateDirectoryW`), set on one that is there through its handle (`SetSecurityInfo`), and read through the open handle (`GetSecurityInfo`); this account is its own token's user (`GetTokenInformation`); `icacls` with the account's SID | server: the data folder, the token, the env file, the log, dumps, tapes |
| a process known again: whether it runs, when it started, its command line; ended with what it started when the id is still that process | `known`, `Known::started`, `Known::command_line`, `Known::end` | the process table (`sysinfo`); a forced shutdown of its process group and itself (`nix`) | the process table (`sysinfo`); it held open (`OpenProcess`), its making time compared (`GetProcessTimes`), and its tree's job opened by name and ended (`OpenJobObjectW`, `TerminateJobObject`) | server: what an earlier run left (`leftover.rs`) |
| a `PATH` taken apart and a program found on it | `find_program` | the standard library's `split_paths`; the name as given | the same; a name that ends in `.com`, `.exe`, `.bat` or `.cmd` as given, any other with each of those endings `PATHEXT` names | server: the sandbox's Node and shell |
| whether a file's name can hold a mark | `name_holds` | every mark but `/` and the zero | none of `<`, `>`, `:`, `"`, `/`, `\`, `\|`, `?`, `*`, and no control character; the same list says which names the ordinary form of a path reads as written | channels: a Maildir's flags after `:` |
| a file made a command, runnable as this system runs one | `mark_runnable` | mode 0755 when the file's name holds no dot; a name that holds a dot is data, and its mode is left as it is | nothing is asked of a file: Windows runs it by its name's ending, not by a mark on it | server: a weave's commands laid out (`design_loop.rs`) |
| the name of a program's file | `program_file_name` | the program's name | the name and `.exe` | server: where `stol` is kept (`stol.rs`), which xtask reads too |
| a path made real: absolute, links followed, in the form the programs it is handed to read | `real_path` | the standard library's `canonicalize`; Unix has one form | the standard library's `canonicalize`, then the ordinary form (`C:\…`, `\\server\share\…`) whenever the path fits it, the long form (`\\?\C:\…`) only when it must | server: the files port's `resolve` (`disk.rs`), a folder's place and place root (`folder.rs`); service: a place root's check (`resources.rs`) |
| this machine: the system this program was built for, as the part's own `System`, and its processor | `this_machine`, `Machine`, `System` | the standard library's names (`std::env::consts`) | the same | xtask: `stol`'s release, the package manager, the run's record (decision 0027) |
| what a program started here needs of the environment to run, and nothing more | `kept_names`, `kept_environment` | `PATH`, `HOME`, `LANG`, `TMPDIR` | `PATH`, `PATHEXT`, `SystemRoot` (a program opens no socket without it), `ComSpec`, `TEMP`, `TMP`, `USERPROFILE` | server: weaves (`supervisor.rs`, `WEAVE-start-env`) |
| how far this device's local time stands from UTC at a moment | `local_offset` | `chrono`'s `Local`, from the zone database | `chrono`'s `Local`, from the system's own call | server: the clock, for the date a run is told (`run.rs`, `RUN-today`) |
| where a person's data of apps is kept | `app_data_folder` | `~/Library/Application Support` on a Mac; `$XDG_DATA_HOME` or `~/.local/share` elsewhere | `%APPDATA%` | server: the default data folder (`args.rs`); xtask |

A program a test can run, made from a script's text, is the next row: the test kit asks for it,
and it goes in this part as one more module and one more function in each system's file.

## Known differences

Each of these is what the system does, not a gap; a caller that must not depend on one says so.

- **A process that ended by itself.** On both systems the tree's program alone is waited for, and
  once it has ended nothing is ended for it. What it left running stays. On Windows the job
  object's handle closes when the tree is dropped, and the processes in it go on.
- **A tree's program and the console.** On Unix the program leads its own process group, so the
  interrupt typed in this program's terminal does not reach it. On Windows it is started with
  `CREATE_NO_WINDOW`: it gets a console of its own with no window, so no window opens for it when
  this program is a windowed app, and Ctrl-C typed in this program's console does not reach it.
  Tried on this desk: the tree's program lists itself alone on its console, where a program the
  standard library starts lists this program's processes beside it.
- **A folder that is there, narrowed.** On both systems `make_private_folder` makes each missing
  folder private as it makes it, and narrows a folder that is there. On Unix the folder's mode
  becomes 0700, which closes what is inside to others by closing the way in. On Windows its access
  list becomes the one entry, and Windows passes that entry on to each file and folder inside that
  takes its entries from the folder, so their lists change too; one inside with entries of its
  own keeps them. Tried on this desk: a folder made with `mkdir`, with a file in it, both with
  the entries of the folder above, came out with one entry each.
- **Why a file is not private on Windows.** Private is: an access list in which every entry that
  lets anyone in is this account's, and an owner that is this account or the group
  Administrators, whose members may take any file anyway; a folder's entry must also go to what
  is made in it. An entry taken from the folder above counts like any other, so a file written
  with a plain write into a private folder, whose one entry is inherited, is private, and a file
  in an ordinary folder is not. `NotPrivate::cause` says why as a value on both systems
  (`Cause`): entries for others given directly, or no access list at all (a FAT or exFAT drive
  keeps none); entries for others taken from the folder above; another owner; not a plain file or
  folder; the thing at the path is itself a link. On Unix the cause is always entries for others,
  told by the mode. The `icacls` line names the account by its SID (`*S-1-5-21-…`), so no other
  account of the same name is ever meant, and names each other account's entry it removes.
  Administrators and the system's own account are not counted on either system: no system keeps
  a file from them.
- **An elevated program.** An elevated program's token makes the group Administrators the owner
  of what it makes by default. What the part makes is owned by the account itself whether the
  program is elevated or not, because the part sets the owner in the call that makes it; a file
  another elevated program writes into a private folder is owned by Administrators, which counts
  as private, as above.
- **A file opened only when it is private.** On Unix the part reads the open file's own mode. On Windows
  the file is opened first and its owner and access list are read through that open handle, so
  the file checked is the file read, whatever is put at its path meanwhile.
- **A link at the end of the path.** On Unix the file a link at the end of the path leads to is
  opened and checked. On Windows the thing at the path is opened itself, never followed, and a
  link or a junction there is refused (`Cause::Link`), so what is checked is never other than
  what the path names. A link or a junction above it, as for a data folder under OneDrive or
  behind a junction, is followed on both systems: what keeps the secret is the access list of the
  thing at the end, read through its own handle. Tried on this desk: a private file made, checked
  and opened through a junction above it.
- **Being asked to stop.** Windows passes a log-off and a shut-down to a program's console
  handler only while the program has loaded no window library; a windowed app hears them from its
  window. After the console closes, a log-off or a shut-down, Windows ends the program about five
  seconds later, whatever it is doing, which is less than the ten seconds a stop may take
  (`WEAVE-stop`); each weave then stops because its standard input closed. On Unix the listening
  can end; on Windows tokio's never does.
- **A process an earlier run left.** On Unix the server forces a shutdown of its process group, then of the process itself.
  On Windows the tree's program was made suspended, and put in a job named for it,
  `Local\thread-flow-tree-ID-START` (its id, and its start in whole seconds, as the note of
  `WEAVE-left` holds them), before it ran; the program gets a handle of its own to that job,
  which it does not pass on, so the name lasts while the program runs, though the run that started
  it has ended. A later run holds the process open first, which keeps its id from being given to
  another, compares its making time with the known one, then opens the job by its name and ends
  it: every process in it ends, one whose parent has ended among them. The name is made once:
  a job of that name already there is never taken, and the program then does not start. What
  escapes is only what was never in the job: a process another service starts on a program's
  asking (the task scheduler, a COM server), and nothing else, since the job lets no process
  leave. A process that runs in no job of its name, as a program that closed the handle it was
  given, is ended alone, and `Known::end` says so. Tried on this desk: a `sh` that started
  `sleep` in the background, its tree dropped, then known again by its id and ended; the `sleep`,
  which a search by parents' ids had not found, ended with it. On both systems the process
  is ended only when it is still the one known: its start time must be the known one.
- **A start time the system does not say.** The process table says 0 for a process this account
  cannot open. That is no time: `Known::started` is none, such a process is never taken for one
  that was noted, and it is never ended by `Known::end`.
- **A start time counted from a boot that moves.** Linux keeps a start as the time since the
  boot, and the table adds the boot's time on the wall clock, which Linux works out again at each
  look and which moves when the clock is set. Two looks at one process then read starts a second or
  more apart, and a process stopped being known as the one its note names (the supervisor's test of a
  process the system does not stop failed so on the Linux pipeline). On Linux `Known::started`
  reads the boot's time once, at a program's first look, and counts every later look from it.
- **A process that has ended.** A process runs from its start until it ends, on both systems.
  Unix keeps one that has ended in its table, as a zombie, until its parent asks how it ended;
  Windows keeps one, openable, while anything holds a handle to it, with its exit code set. Either
  is not known, and is never ended in its name. The system's file says so in one place (`ended`
  on Unix, `running` on Windows), which `known` asks, and so the server's look at what an earlier
  run left, and which `Known::end` asks again, on Windows through the handle it then holds.
- **A path made real.** The standard library writes every real path on Windows in the long
  form (`\\?\C:\…`), which has no limit of 260 characters and reads each name as it is; `git`,
  `sh`, `node` and most programs do not read it. `real_path` writes it in the ordinary form
  instead whenever that form reads as the same path: shorter than 260 characters, and no name in
  it that the ordinary form reads otherwise (one that ends in a dot or a space, a device's name
  such as `CON`, `NUL` or `COM1`, or one that holds a mark Windows keeps out of names). Otherwise
  it stays long, and a program that cannot read it could not have read that place at all. On
  Unix a path has one form. Every path the workspace makes real goes through it, so a path's form
  is settled once, and two paths made real compare alike.
- **A path that goes on through a file.** Unix says `NotADirectory` when a part above a path's
  end is a file; Windows says only that the end is not there. The files port's `resolve` asks,
  when a part is not there, whether the part above it is a folder, so both answer
  `NotADirectory`.
- **A program on the `PATH`.** Windows starts as a program only a file that ends in `.com`,
  `.exe`, `.bat` or `.cmd`. A name with one of those endings is found as it is; any other is found
  under each of them that `PATHEXT` names, in its order. A `PATHEXT` that is not set, is empty,
  or names none of them counts as `.COM;.EXE;.BAT;.CMD`; `.js`, `.vbs` and the other endings it
  often lists are never chosen, since Windows opens such a file with another program.

## Invariants

1. **No source outside this part names a system** (decision 0025, point 1). No `cfg(unix)`,
   `cfg(windows)` or `target_os`, no `std::os::`, no program run from `/bin`, outside
   `crates/system`; the shell keeps `target_os` for what one system alone has. No check holds it
   yet; the tests lane adds the test of point 6, which reads the workspace's source.
2. **Each thing is written for every system with one signature, and no body does nothing.** A
   system with neither file stops at `compile_error!` in `src/lib.rs`.
3. **Nothing is ended in the name of an id given away.** `Tree::end` does nothing once the program
   has ended by itself; `Known::end` asks the system again and ends nothing unless the process of
   that id started at the known time, which it never takes from a start time of 0 (`WEAVE-left`).
4. **A private file is private from the moment it exists.** `make_private_file` makes the file
   with its rights, never narrows them after a write, and never takes over a file already there.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a system with no file | `compile_error!` in `src/lib.rs` |
| a caller that says signal, group, mode or handle | the part's items are named for the need; none takes a signal or a mode |
| a forced shutdown aimed at an id the system gave to another process | `Tree::end` checks the program has not ended; `Known::end` reads the process again and compares its start time |
| a tree's program that left its group escapes `Tree::end` | on Unix the server forces a shutdown of the program itself after its group; on Windows the job lets no process leave |
| a private file that was open for a moment | made with its rights in the one call that makes it (`open` with a mode on Unix, `CreateFileW` with a security descriptor on Windows), and on Windows read back through its handle before it is handed out |
| a file checked, and another read | on Windows the check reads the open handle the read uses; on Unix the open file's mode |
| a reason told apart by its words | `NotPrivate::cause`, a value |
| an ask to stop with nothing to close | `Tree::ask_to_stop` answers `Unsupported` when the command gave no pipe |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| the system refuses to end a tree | `Tree::end`'s error, which the supervisor and the runner write in their notes |
| a process cannot be known | `known` answers none, and the note is taken as not the process's (`WEAVE-left`) |
| a folder cannot be narrowed | `make_private_folder`'s error: the system's words when it refuses the change, or a `NotPrivate` when the folder is a link, or is still open to others after the change |
| no request to stop can be heard | `asked_to_stop`'s error, and the server does not start; `Heard::ListeningEnded` later, and the server stops; the shell does neither |

None of these has a test yet: the part's tests are the tests lane's, after this one.

## Non-goals

- No policy. The part ends, asks, makes and finds; the server decides when.
- No second way to do one thing on one system. Where the two systems can share a way, they do:
  the ask to stop is the closed standard input on both.
- No `unsafe` outside `src/windows/calls.rs` (decision 0026).

## The one `unsafe` module

`src/windows/calls.rs` holds every call into Windows, and is the one module of the workspace
where `unsafe` is allowed. Every other crate keeps the workspace's `unsafe_code = "forbid"`. This
part writes the workspace's lints out in its own manifest, with `unsafe_code` as `deny`, since
Cargo takes no mix of `workspace = true` and a lint of the crate's own; `src/lib.rs` denies
`unsafe_code`, `unsafe_op_in_unsafe_fn`, clippy's `undocumented_unsafe_blocks` and
`multiple_unsafe_ops_per_block` as well; and `src/windows.rs` allows `unsafe_code` on the module
`calls` alone. Its rules:

- each `unsafe` block does one thing, and its `// SAFETY:` comment says why that is sound;
- each sits in a small safe function; a handle Windows gives becomes an `OwnedHandle` or a `File`
  in the next statement, and an owning type holds memory Windows allocates (`GetSecurityInfo`'s
  descriptor) and frees it with `LocalFree`;
- no raw handle or pointer leaves the function that made it, except inside one of those types;
- safe Rust does what it can outside it: `src/windows/access.rs` builds the security
  descriptor the part gives Windows and reads the one Windows gives back, as bytes, with every
  bound checked; it reads this account's SID out of the token's answer as bytes, by its offset, without following
  a pointer.

The part makes a path given to those calls whole and puts it in the verbatim form `\\?\`, so a
path longer than 260 characters works, and a path already in that form, as `real_path` gives a
long one, stays unchanged.

## Dependencies

The check of each library against crates.io and OSV ran on 2026-12-17 (`decided-library-acceptance-criteria`).

| library | what it does here | version | license | last release | use | warning |
|---|---|---|---|---|---|---|
| `process-wrap` | the tree: a process group on Unix; on Windows the program made with its flags, and let run once in its job | 11.1.0 | Apache-2.0 OR MIT | 2026-12-09 | 35.6 million downloads | none |
| `sysinfo` | the process table: whether a process runs, its start, its command line, its parent | 0.40.5 | MIT | 2026-11-30 | 277 million downloads | a version that starts at 0 |
| `nix` | on Unix, `killpg` and `kill` for a process known again and its group | 0.32.0 | MIT | 2026-11-17 | 1.1 billion downloads | a version that starts at 0 |
| `windows-sys` | Windows: Microsoft's own declarations of Windows' functions, which `src/windows/calls.rs` calls | 0.101 | MIT OR Apache-2.0 | 2026-11-30 | 2.19 billion downloads | none |
| `tokio` | the requests to stop, on both systems | as the workspace | MIT | as the workspace | as the workspace | none |

The part takes `process-wrap` with its `creation-flags` feature on Windows; the job is the part's own, since `process-wrap`'s job has no name and a later run could not open it again.
`windows-sys` is Microsoft's (the `microsoft/windows-rs` repository), declares the functions and
adds no code of its own; the part takes it with the features its calls need (`Win32_Foundation`,
`Win32_Security`, `Win32_Security_Authorization`, `Win32_Storage_FileSystem`,
`Win32_System_JobObjects`, `Win32_System_Threading`), and its version is a range, not
a pin.

None has a known vulnerability in OSV for its version, and none sends anything anywhere.
`windows-acl` and `windows-permissions`, the most used libraries for access lists, have had no
release since 2021, and fail the check of a release in the last year; `clack-private-fs`, which
the part used before, did not pass its review (decision 0026). `kill_tree` (0.2.4, MIT), which ends
a process by its handle, has had no release since 2024-02-12. `sysinfo` stays for the process
table, which the part reads on both systems; it no longer ends a process.

## Checks

| check | what it holds |
|---|---|
| `cargo check -p thread-flow-system -p thread-flow-server` | each system's file has every function the part calls, with its signature |
| `cargo clippy -p thread-flow-system -p thread-flow-server -- -D warnings` | the workspace's lints, `unsafe_code` forbidden among them; in this part `unsafe` only in `src/windows/calls.rs`, where each block has its `// SAFETY:` comment and does one thing |

The part's own tests, and the test that no source outside it names a system, come with the tests
lane. The pipeline proves a Unix build, not a Windows desk.
