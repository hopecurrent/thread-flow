# The domain has no IO

Branch `work/E1`, worktree `D:/hopecurrent/wt/tf-E1`. Task E1 of
`design/notes/2026-12-22-moving-the-weaves-out.md` (pull request #139): a new
test reads `crates/domain/` and fails if the domain reaches for IO, so a check
holds the domain's no-IO boundary (decision 0009) rather than the crate graph
alone.

The model is `no_source_outside_the_part_names_a_system` in
`crates/system/tests/one_part.rs:429`: it reads the workspace's source, refuses
a pattern, and reports each place as `FILE:LINE: FORM`, with companion tests
that plant a form and catch it, plant a look-alike and let it pass,
and show the check read something.

## What "IO" means here

The domain must not depend on a crate that performs IO. Decision 0009 names the
two: the ports (one trait per outside thing: store, mail, model, clock, ids,
files) and the store's implementations (`persistence`). The standard library's
modules that open something are IO too, and `design/seams/domain.md` (non-goal
1) says the domain opens no file, socket, process, environment, or clock.

Two standard-library modules are **not** refused, and this is deliberate, not a
weakening:

- `std::io`: the domain uses `std::io::Error` and `std::io::ErrorKind` as a
  *type* in a `From` impl (`crates/domain/src/practice.rs:316`,
  `crates/domain/src/resource.rs:170`). That is not IO.
- `std::time`: the domain uses `SystemTime`, `Duration`, and `UNIX_EPOCH` as
  *value types* passed in; it never calls `SystemTime::now()` or `Instant::now()`
  (checked: no `now()` anywhere under `crates/domain/src`). Reading the clock
  is the clock port's job, not the domain's.

`design/seams/domain.md:107-110` proposes refusing `std::time::SystemTime` too,
but that would fail on the current, correct code (the domain holds
`SystemTime` values), so the check does not follow that line.

## What the check reads

Both, as the task asks, and why:

- **`crates/domain/Cargo.toml`, the `[dependencies]` table.** The check holds
  this table to `ALLOWED` (`serde` and `serde_json`), the crates the domain
  may depend on, which perform no IO. This is the manifest rule
  `design/seams/domain.md:107-110` proposes ("no dependency but `serde`"). The
  check uses an allowlist rather than a denylist of IO crates because a
  denylist cannot name every IO crate: the workspace alone holds `ports`,
  `persistence`, `channels`, `inference`, `walk`, `system`, and the rest, and
  `rusqlite`, `tokio`, and `reqwest` sit outside it. The check skips
  `[dev-dependencies]`: the domain's tests legitimately use the store's fakes
  (`crates/domain/tests/assignment.rs:21-23` and friends name
  `thread_flow_persistence` and `thread_flow_ports`).
- **`crates/domain/src/**`, the imports.** The source must not name the IO
  crates (`thread_flow_ports`, `thread_flow_persistence`) or the standard
  library's IO modules (`std::fs`, `std::net`, `std::process`, `std::env`). The
  check reads `src` alone, not `tests`, for the same reason it skips the
  dev-dependencies.

The check reports each place as `FILE:LINE: FORM`, for example
`crates/domain/Cargo.toml:19: the dependency `rusqlite`` or
`crates/domain/src/lib.rs:7: the module `std::fs``.

## The crate graph holds some of the boundary, not all

Adding `thread-flow-ports` (or `thread-flow-persistence`) to the domain's
`[dependencies]` makes Cargo itself refuse with a cycle, since `ports` and
`persistence` depend on `domain`. The same cycle holds `service`, `server`,
`cli`, `testkit`, and `rubric`. But `channels`, `inference`, `walk`, `system`,
and `xtask` do **not** depend on `domain`, so Cargo would accept the domain
depending on any of them. The manifest allowlist is what catches those.

## Filename

The task names `crates/xtask/tests/domain.rs`. The plan's text
(`design/notes/2026-12-22-moving-the-weaves-out.md:101`) names
`crates/xtask/tests/domain_io.rs`. Followed the task: `domain.rs`.

## Evidence

### The check passing

```
$ cargo test -p xtask --test domain
running 5 tests
test an_io_dependency_is_caught_but_a_dev_dependency_is_not ... ok
test each_planted_reach_is_caught ... ok
test what_only_looks_like_io_is_not_caught ... ok
test the_check_reads_the_domain ... ok
test the_domain_reaches_for_no_io ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

### The same test failing after a forbidden dependency

`rusqlite.workspace = true` added under `[dependencies]` in
`crates/domain/Cargo.toml`:

```
running 1 test
test the_domain_reaches_for_no_io ... FAILED

failures:

---- the_domain_reaches_for_no_io stdout ----

thread 'the_domain_reaches_for_no_io' (22032) panicked at crates\xtask\tests\domain.rs:313:5:
1 places in the domain reach for IO:
crates/domain/Cargo.toml:19: the dependency `rusqlite`


failures:
    the_domain_reaches_for_no_io

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out
```

### The same test failing after a forbidden import

`use std::fs;` added to `crates/domain/src/lib.rs`:

```
running 1 test
test the_domain_reaches_for_no_io ... FAILED

failures:

---- the_domain_reaches_for_no_io stdout ----

thread 'the_domain_reaches_for_no_io' (26836) panicked at crates\xtask\tests\domain.rs:313:5:
1 places in the domain reach for IO:
crates/domain/src/lib.rs:7: the module `std::fs`


failures:
    the_domain_reaches_for_no_io

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out
```

### Restored, and the whole crate

```
$ cargo test -p xtask --no-fail-fast
unittests src\main.rs   test result: ok. 87 passed; 0 failed
tests\app.rs            test result: ok. 13 passed; 0 failed
tests\build.rs          test result: ok. 4 passed; 0 failed
tests\domain.rs         test result: ok. 5 passed; 0 failed   (this task's new test)
tests\keep.rs           test result: ok. 10 passed; 0 failed
tests\knowledge.rs      test result: ok. 1 passed; 0 failed
tests\live.rs           test result: ok. 18 passed; 0 failed
tests\migrate.rs        test result: FAILED. 0 passed; 2 failed
tests\plans.rs          test result: FAILED. 1 passed; 2 failed
tests\questions.rs      test result: ok. 1 passed; 0 failed
tests\release.rs        test result: ok. 2 passed; 0 failed
tests\stol.rs           test result: ok. 1 passed; 0 failed
tests\story.rs          test result: ok. 2 passed; 0 failed
```

The `migrate` and `plans` failures are environmental and pre-existing: this
desk holds a real store under `%APPDATA%\thread-flow`, which
the migrate plan names and the kept baselines do not, and `live` needs the
sandbox runtime. Both targets fail the same way on the base commit
(`e34e862`) with this task's change stashed, so this task did not cause them.
Every other target passes, `domain.rs` among them.
