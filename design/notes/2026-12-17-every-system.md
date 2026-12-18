# One body of code for every system

For the owner, and for each session that changes stol or Thread Flow from here on. It says how
both become programs for Windows, macOS and Linux at once, by moving what differs between
systems behind one seam in each repository, never by adding a Windows branch where a Unix one
stands. It resolves when both pipelines run their tests on Windows and on a Unix, and the check
in rule 5 is part of each.

The owner, Dec 17: the code becomes independent of the system as the work goes, by refactoring,
and the work adds nothing on the side where a refactor is the right thing.

## Where the code stands today

Read Dec 17. Both repositories grew on macOS.

- **stol** names Unix directly: `nix` signals, `killpg`, `process_group(0)` and file modes in
  `crates/server/src/command.rs`, `tokio::signal::unix` in `main.rs`. It does not compile on
  Windows.
- **Thread Flow** compiles on Windows, and that is the problem to look at: it does so through
  about twenty `#[cfg(unix)]` blocks spread over `run.rs`, `runner.rs`, `supervisor.rs`,
  `leftover.rs`, `env_file.rs`, `log.rs`, `dump.rs` and `tapes.rs`, each with a second body that
  does nothing. On Windows a script's children are not ended, no file is private, a file open to
  every account reads as closed (`env_file.rs`, `open_to_others` answers `false`), the server
  finds no process left behind, and nothing ever asks a weave to stop. The program builds and
  silently drops five of its promises.
- The callers speak in Unix's words: a `Signal` trait that sends `"-TERM"` to a process id, a
  mode `0o600`, a group id. No one can write a Windows body behind those words without
  pretending.
- The tests make a program by writing `#!/bin/sh` and setting mode `0o755`, in each test file.

## The rules

1. **One seam in each repository holds everything that differs by system**: in stol a module
   `system` in the server crate (its decision 0054), in Thread Flow a part of its own,
   `crates/system`, since the server, the test kit, xtask and the shell all ask it (decision
   0025). Each has one file for Unix and one for Windows. Outside it, and outside the
   Tauri shell's own per-system features, no code names a system: no `cfg(unix)`, `cfg(windows)`
   or `target_os`, no `std::os::`, no `nix`, no path to `/bin`.
2. **The seam's names say what its caller needs, never how a system does it.** A caller
   asks for a tree of processes that ends together, a file only this account reads, a request to
   stop. It never says signal, group, mode, or handle.
3. **Each thing the seam offers has a body for both systems, with one signature.** No body
   does nothing. A system that cannot do a thing does not compile, so a third system
   is a known amount of work and never a silent gap.
4. **What a library already does on both systems comes from the library** (the spec's
   `decided-library-search-order`). stol denies `unsafe`, and Windows' own calls need it, so
   there this is also the only way.
5. **A check holds rule 1**: a test reads the source and fails on a system's name outside the
   seam. Without it the rule lasts until the next change.
6. **The pipeline runs both systems**, Windows beside the Unix it runs now. Until then this desk
   proves a change for Windows only.
7. **A refactor and a new behaviour are separate commits** (stol's "one commit, one kind"). The
   first commit moves the Unix code behind the seam and changes nothing a test can see; the
   second adds Windows.
8. **A test makes a program through one helper in the test kit**, which gives a thing the system
   can run. No test sets a mode.

## What the seam offers

| the caller needs | Unix does it with | Windows does it with | who asks today |
|---|---|---|---|
| a command started so that all it starts ends with it; ended at once; left alone when it ended by itself | a process group, `SIGKILL` to the group | a job object, closed | stol `command.rs`; Thread Flow `runner.rs`, `supervisor.rs` |
| a running program asked to stop cleanly | `SIGTERM` | its standard input closed (`stol --stop-with-stdin`, in stol since Dec 15) | Thread Flow `supervisor.rs` |
| to hear that something asked this program to stop | `SIGINT`, `SIGTERM`, `SIGHUP` | Ctrl-C, Ctrl-Break, the console closing | stol `main.rs`; Thread Flow `run.rs` |
| a file only this account reads, and whether one is | mode `0600` | an access list of the one account | Thread Flow `run.rs`, `env_file.rs`, `log.rs`, `dump.rs`, `tapes.rs` |
| whether the system can run a file, and how to start it | the execute bit; started directly | a name Windows runs (`.exe`, `.cmd`, `.bat`) started directly; any other file started with `sh` | stol `command.rs` |
| the program that runs a line | `sh` on the `PATH` | `sh` on the `PATH` (Git's) | stol `command.rs` |
| a process known again after a restart: its id, when it started, its command line | `/bin/ps` | the system's process table | Thread Flow `leftover.rs` |
| a `PATH` taken apart and a program found on it | `:` | `;`, and the endings Windows runs | Thread Flow `sandbox.rs` |

Asking a weave to stop by closing its standard input can become the one way on every system,
which would take the signal out of Thread Flow altogether. That is a change of behaviour on
Unix, so it gets its own decision, after the move.

## Choices taken, each one a later commit can undo

- **`sh` runs a line on every system.** Windows has no `sh` of its own; Git's is the one
  expected. A weave's commands are shell scripts today, and a second language for lines on
  Windows would make every weave two weaves.
- **The process tree comes from the `process-wrap` crate** if it passes the spec's four tests
  for a library when the worker reads it (license, a release in the last year, no known
  vulnerability, nothing sent home). It does a process group on Unix and a job object on
  Windows behind one type.
- **The two repositories each have their own seam.** stol offers its Rust to no one (its
  decision 0019), so Thread Flow cannot borrow it.

## The order

Each step is one brief, built by a worker that does not touch the tests of the code it changes
(`T-read-only`); a second worker makes the tests.

| # | repository | step | proven by |
|---|---|---|---|
| 1 | stol | decision 0054, the seam, Unix moved behind it, Windows written | it compiles on Windows; its Unix tests still pass |
| 2 | stol | the tests make programs through one helper; the seam's own tests; the check of rule 1 | `cargo test` on Windows and on a Unix |
| 3 | stol | the pipeline runs Windows; a release carries a Windows program | a release with four assets |
| 4 | Thread Flow | a decision, the seam, the twenty `cfg` blocks moved behind it with their Unix bodies, the callers' words changed | no test changes its result on a Unix |
| 5 | Thread Flow | Windows written for each thing the seam offers | the seam's tests on Windows |
| 6 | Thread Flow | the test kit's helper; the 16 test errors gone | `cargo xtask test` on Windows |
| 7 | Thread Flow | the shell: the Windows icon, notifications, the key in Windows' own store | the window opens on this desk |
| 8 | Thread Flow | `stol.pin` and `cargo xtask stol` take the Windows release; `cargo xtask check` and `setup` on Windows; the pipeline runs Windows | the pipeline |
| 9 | Thread Flow | the script sandbox's Windows setup | a card's script runs in it on this desk |

**Step 8, the pipeline's part, written Dec 17.** `.github/workflows/check.yml` is one job over
macOS, Linux and Windows, and its required status `check` passes only when all three pass; its
header says what each runs and why. `.github/workflows/mobile.yml` builds the shell's library
for Android and iOS and blocks nothing. What waits: stol's release with a Windows asset and
`--stop-with-stdin`, then `stol.pin` moved to it. Until then the weave's tests fail on every
system and Windows cannot fetch `stol`, so `check` stays red. On Windows the nextest profile
`ci-windows` leaves out by name the tests that run a script in the sandbox, since a runner has
no machine-wide sandbox install.

**The pin moved, Dec 17.** `stol.pin` names `v0.1.0-rc.3`, stol's first release with a Windows
program and `--stop-with-stdin`, so that wait is over: `cargo xtask stol` fetches and keeps
`stol.exe` on Windows. On this desk, with the real `stol`, the weave's tests of `walk` and the
card that needs no weave pass. The card that goes through the weave passes the weave, and its
doer then runs out of the test's sixty seconds, each step taking seconds; the sandboxed tests of
`runner` fail where node starts inside the sandbox, which this desk has not set up (step 9).

Steps 1 to 3 come first because Thread Flow runs no weave on Windows until stol does. The model
tests in [`2026-12-17-local-model.md`](2026-12-17-local-model.md) need none of this and run
beside it.

## Step 9, the script sandbox on Windows: what the first pipeline run showed, Dec 17

Where step 9 starts. On this desk, which has the runtime's machine-wide install, a script runs
in the sandbox only once the server starts it with three things fixed:

- **The environment.** The server clears a script's environment and keeps the names in
  `runner::KEPT`. Without `SystemRoot`, Node ends at once (status 134, `ncrypto::CSPRNG`), and
  without `LOCALAPPDATA` the runtime's `srt-win` refuses to start. With both, a script runs.
- **The home denied.** The settings deny read of the whole home. On Windows the runtime writes
  that as a deny entry inherited by every file of the profile, which ran for over 150 seconds
  until cut off. The sandbox's account reads nothing of the profile unless granted, so the
  sandbox may not need the deny there.
- **Node's folder.** `sandbox::prefix_of` takes the folder two levels up from `node`, as in
  `PREFIX/bin/node`; on Windows that is `C:\Program Files`, and Windows refuses the grant to read it
  (error 5). Node's own folder is its prefix there.

Fixing the environment alone would let a server on Windows walk the profile's permissions for
each script, so the work changes none of it yet.

## What runs side by side

The owner, Dec 17: work that can go side by side is a sign the design is right. Each lane
owns its files and no two write the same one; a lane that must wait says on what.

This repo's lanes, their state and what each waits on are in [`LANES.md`](../../LANES.md).

Each lane has its own worktree and branch, so no two builds or commits meet. Where a lane waits,
the wait is on an interface, never on a file.

## What this desk cannot prove

The desk is Windows. This desk proves only that a step that moves Unix code compiles for Windows.
One of two places tells whether Unix still passes: the Ubuntu inside WSL, which has no
Rust yet, or GitHub's pipeline once a session pushes a branch. Both are the owner's to allow.

## A tape's times, done in the second code pass of Dec 17

A tape writes every path it records with `/` between parts on every system, and now writes the
entry the store takes in the domain's written form of an entry, never its `Debug` text, whose time
differed by system (`SystemTime { tv_sec: …, tv_nsec: … }` on Unix, `SystemTime { intervals: … }`
on Windows). `design/seams/service.md`, invariant 13, and `design/seams/domain.md`, invariant 10,
say the shape.

- **One form, owned by the domain.** `Entry` and every type inside it derive `serde::Serialize`
  and nothing else: the form is write-only, so no record comes from its text and skips its
  constructor. The domain already depended on `serde`, and already wrote `Terms`, `What`,
  `DoerId`, `PracticeRef`, `ModelUse` and `GateOutcome` this way; the store already keeps
  `DoerId` and `PracticeRef` in that form. A form of the tape's own in the service would have
  been a second list of every change that a new change could miss. The store's columns are not
  a written form the tape could share: they are SQL columns, and the service does not depend on
  `persistence`.
- **A time is two numbers**, `{"secs_since_epoch": S, "nanos_since_epoch": N}`: the form
  `clock.now`'s answer already had on the tape, and the same two numbers the store keeps in its
  columns. RFC 3339 text would have been a third form of the same fact.
- **An enum is its kebab-case name** (`"report-done"`, `"card-maker"`), as the domain's enums
  already were; a doer and a wait carry a `kind` tag, as `DoerId` is; a change is the object
  named for its kind (`{"draft": {…}}`), since one change has a field named `kind`.
- **An error's kind** on a tape was its `Debug` name; the tape now writes it from the one table that
  reads it back, and a kind outside the table is `Other` both ways.
- **The text of an error the system gave stays unchanged.** That text (`No such file or directory (os error
  2)`) differs by system. A replay hands it back to the core and never compares it, so a
  tape still replays on another system; making it the same would change what a person reads, which
  is not this pass's to decide. Fault and view texts that quote a value with `{:?}` quote a string
  or name a refusal; that text is the same on every system.

Decision 0015 says a change to the run's recorded shape is a deliberate tape change, visible in
review, and promises no replay of an earlier form. The test lane makes the baselines under
`crates/service/tests/scenarios/baselines` and the kept tape `crates/server/tests/tapes/first-session`
again; a replay of the old tape differs only in each `store.append`'s
arguments.
