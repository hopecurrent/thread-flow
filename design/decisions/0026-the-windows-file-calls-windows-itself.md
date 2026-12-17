# 0026. The Windows file calls Windows itself

- Status: Accepted
- Date: 2026-12-17
- Affects: `crates/system` (its Windows file, its manifest and its lints); `design/seams/system.md`
- Refines: decision 0025, point 5, for the system part's Windows file only

## Context

The system part (decision 0025) keeps a file only this account reads. On Windows that means an
access list: a protected list with one entry, full control for this account, set when the file
is made. The part took this from the crate `clack-private-fs` 1.0.0. A review of its source found
it unfit for a product: one maintainer, little use, written as the inner adapter of another app,
dozens of `unsafe` blocks over Windows' calls, an exact pin of `windows-sys`, and no way to narrow
an access list that is already there. That last gap is why Windows refused an existing folder open
to others where Unix narrows it, and the part told the crate's refusals apart by the words of its
messages.

The second place the Windows file leaned on something outside it: a process an earlier run left
was ended through `sysinfo`, which runs `taskkill.exe` once for each process, by its id alone.

The workspace forbids `unsafe` (`unsafe_code = "forbid"` in the root `Cargo.toml`). Windows'
interfaces are C functions, and every call to one is `unsafe` in Rust.

The owner, Dec 17: for private files on Windows, use only what comes with Windows.

## Decision

1. **The system part's Windows file calls Windows' own interfaces through Microsoft's own
   bindings, `windows-sys`, and no third-party crate stands between.** `windows-sys` is
   Microsoft's (the `microsoft/windows-rs` repository); it declares the functions and adds no code
   of its own. It is taken with the features the calls need and no others.
2. **`unsafe` is allowed in one module of the part, `crates/system/src/windows/calls.rs`, and
   nowhere else.** This is the one written exception to the workspace's rule. Every other crate
   keeps `unsafe_code = "forbid"`. In the part, `unsafe_code` is `deny` for the whole crate and
   allowed on that one module alone; `unsafe_op_in_unsafe_fn`, clippy's
   `undocumented_unsafe_blocks` and `multiple_unsafe_ops_per_block` are `deny`.
3. **Each `unsafe` block does one thing, says why it is sound in a `// SAFETY:` comment, and sits
   in a small safe function that owns the handle or the memory it touches.** A handle becomes an
   `OwnedHandle` or a `File` at once; memory Windows allocates is freed by an owning type's
   `Drop` (`LocalFree`). No raw handle or pointer leaves the function that made it, except inside
   an owning type. What can be done in safe Rust is: the access list is built and read as bytes,
   with bounds checked, outside the module.
4. **What the Windows file now does itself:** a file and a folder are made with their access list
   in the same call; an access list that is there is narrowed through the open handle; whether a
   file is private is read from the open handle, and the reason it is not is a value, never text;
   this account is the process's own token's user; and a process an earlier run left is ended
   through handles held on it and on what it started.

## Considered and refused

- **A third-party crate** (`clack-private-fs`, or another): refused for the review's reasons
  above. The libraries for access lists that are most used (`windows-acl`, `windows-permissions`)
  have had no release since 2021 and fail the check of a release in the last year.
- **Running `icacls.exe`**, which comes with Windows and needs no `unsafe`: refused. It is a
  program run by name, so the one that runs is the one the `PATH` finds. It cannot set the access
  list in the same call that makes a file, so a file holding a secret would exist for a moment
  with the rights it takes from its folder. Its output is text for a person, in the language of
  the system, and parsing it is brittle.
- **`taskkill.exe`** for a process left behind: refused for the same first reason, and because it
  ends one process at a time by an id that may by then be another process's.

## Consequences

- `clack-private-fs` leaves the workspace. `sysinfo` stays for the process table (whether a
  process runs, when it started, its command line), which the part reads on both systems.
- The difference "a folder open to others" leaves `design/seams/system.md`'s "Known differences":
  Windows narrows a folder that is there, as Unix does.
- `NotPrivate` says why as a value (`NotPrivate::cause`), on both systems.
- A reviewer of the part reads one module for every `unsafe` block, and the part's checks hold
  the rules of point 3.
