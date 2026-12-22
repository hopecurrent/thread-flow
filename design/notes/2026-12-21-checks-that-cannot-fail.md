# Checks that cannot fail

The owner, 2026-12-21: *"same with all checks not running that say pass."* This note lists every
other way this tree reports success without having done the work, each with the command and its
real output that proves it, what it would hide, and the smallest honest fix. It is an audit: it
changes no Rust, test, spec, workflow or config.

The known instance is named, not re-proved: the weave's Vale prose pass fails with
`E100 [--config] Runtime error` on every file while `cargo xtask lint` says
`clean in what ran; 1 check skipped: app/node_modules`. Its structural face is visible on the
commit path too — `.githooks/pre-commit` runs the spec's `prose-check.sh`, which printed
`prose: Vale failed on LANES.md; prose not checked: E100 [--config] Runtime error` and still let
the commit through (exit 0). Its fix is another task in another worktree, so it is named here and
not counted as a finding. What follows is everything else.

Resolves with `AGENTS.md` ("`cargo xtask check` is the full run"), `TESTING.md` ("The tools",
"The pull request's check"), `.config/nextest.toml`, `.github/workflows/check.yml`,
`crates/xtask/src/check.rs`, `crates/xtask/src/lint.rs`, `crates/xtask/src/record.rs`, and
`crates/xtask/src/run.rs`.

Ordered by how much damage a false green does.

## 1. `--no-tests=pass`: the Rust test step is green when zero tests run

**Where.** `crates/xtask/src/check.rs:129` —
`capture(&["cargo", "nextest", "run", "--workspace", "--no-tests=pass"])`.

**Proof.** nextest's default is `--no-tests=auto`, which fails when a filter selects nothing.
`--no-tests=pass` overrides that to success. Run against a filter that selects nothing:

```
$ cargo nextest run -E 'test(zzz_no_such_test_zzz)'
    Starting 0 tests across 230 binaries (6009 tests skipped)
     Summary [   0.010s] 0 tests run: 0 passed, 6009 skipped
error: no tests to run
(hint: use `--no-tests` to customize)
$ echo $?      # 4

$ cargo nextest run -E 'test(zzz_no_such_test_zzz)' --no-tests=pass
    Starting 0 tests across 230 binaries (6009 tests skipped)
     Summary [   0.006s] 0 tests run: 0 passed, 6009 skipped
$ echo $?      # 0    <- the flag the check uses
```

The same run without the flag is red (exit 4); with it, green. `cargo xtask check --fast` then
reports `passed: 0 tests; --fast: coverage and mutation skipped` and exits 0.

**What it hides.** A workspace, a profile, or a checkout in which the Rust suite is empty or the
selection vanished reads as a pass. The check's own record line says `passed: 0 tests` and the
exit status is 0, so nothing downstream can tell.

**Smallest honest fix.** Use `--no-tests=fail` (or drop the flag to nextest's `auto`). A run that
selected no test is not a run that passed.

## 2. A skipped tool still passes the whole check

**Where.** `crates/xtask/src/lint.rs:44-101` (each missing tool calls `skipped(...)`), and
`crates/xtask/src/check.rs:113-121`: a `skipped: <tool>` line is recorded as a case but the
verdict stays the lint's exit status (`status.success()`), which is 0.

**Proof.**

```
$ cargo xtask lint
== License: SPDX-License-Identifier in every code file (G-spdx)
== Shell: shfmt and shellcheck (Google's Shell guide)
== TypeScript: tsc, prettier, eslint (Google's TypeScript guide)
   skipped: app/node_modules is not installed; cargo xtask setup
== Clones: jscpd over every language (the spec, D-no-twice)
   ... jscpd compared 519 of the 623 files handed it ...
== Rust: rustfmt, clippy, cargo-semver-checks (Google's Rust guide)
lint: clean in what ran; 1 check skipped: app/node_modules; `cargo xtask setup` installs them
$ echo $?      # 0
```

`cargo xtask check --fast` runs the same lint and returns 0. A missing `jscpd`, `shfmt`,
`shellcheck` or `cargo-semver-checks` is skipped the same way.

**What it hides.** Here the whole TypeScript pass — `tsc`, `prettier`, `eslint` — never ran, and
the run says `clean`. On a desk without `jscpd`, the zero-tolerance clone check (`D-no-twice`)
never runs, so a duplicated block reaches `main` and turns a later macOS leg red on a test the
change never touched. The only guard is the macOS pull-request leg's
`grep -rq '<testsuites .*skipped="0"' "$THREAD_FLOW_RECORDS"` (`.github/workflows/check.yml:163`);
the desk has no such guard, and `cargo xtask check` itself does not fail on a skip.

**Smallest honest fix.** `cargo xtask check` should fail when a lint tool was skipped (the CI grep
already does this on one leg; the check should do it everywhere), or at least the full check
should refuse a skip while `--fast` may name it.

## 3. `--fast` skips coverage and the mutation check, and nothing runs the full check

**Where.** `crates/xtask/src/check.rs:71-77` — under `--fast`, `coverage()` and `mutation()` are
never called. `.github/workflows/check.yml:162` is the only place a workflow invokes the check,
and it invokes `cargo xtask check --fast`.

**Proof.**

```
$ grep -rn 'xtask check' .github/workflows/
.github/workflows/check.yml:162:          cargo xtask check --fast
```

No workflow, hook, or script runs `cargo xtask check` without `--fast`. `check.rs`'s own comment
says "the full check runs once on the integration branch", and `AGENTS.md:81` says
"`cargo xtask check` is the full run: lint, every test, coverage, the mutation check" — but nothing
runs it on `main` either; the push-to-main legs run `cargo nextest` directly.

**What it hides.** The mutation check is the one that catches a test that passes without
exercising the change — this exact class of bug. It never gates a merge. Coverage is never
measured in CI. A change whose lines are covered by a test that asserts nothing survives every
green light the repo has.

**Smallest honest fix.** Add a job on `push: main` that runs the full `cargo xtask check` (coverage
and mutation), or run `cargo mutants --in-diff` on each pull request's changed lines.

## 4. Nineteen `#[ignore]` tests never run, and the record's `skipped="0"` guard cannot see them

**Where.** `crates/xtask/src/check.rs:129` passes no `--run-ignored`, so nextest's default excludes
every `#[ignore]` test. `crates/xtask/src/record.rs:76-106` (`nextest_cases`) reads only `PASS` and
`FAIL` lines, so an ignored test contributes no case and no `skipped` count.

**Proof.**

```
$ cargo nextest list --workspace | grep -c '::'                       # 5990
$ cargo nextest list --workspace --run-ignored all | grep -c '::'     # 6009
$ comm -13 <(cargo nextest list --workspace | sort) \
           <(cargo nextest list --workspace --run-ignored all | sort) | wc -l   # 19
```

The 19 include `thread-flow-server::card_with_ollama` (6 cases), `three_turns`,
`card_maker_tools::add_weave_is_checked_by_the_kept_stol`, the `one_card` and `runner` stol tests,
and the `walk::weave` stol tests — the model path and the stol path. `cargo xtask check` runs none
of them and still passes; the JUnit record's `skipped` count stays 0, so the CI guard
`skipped="0"` cannot see them either. (The workflow's `--run-ignored only` step,
`check.yml:208`, runs the stol ones but excludes `card_with_ollama` and `three_turns` by name.)

**What it hides.** The tests that exercise a real model and the real `stol` binary are unrun on
the desk while the check says green, and the record says nothing was skipped.

**Smallest honest fix.** Have the check pass `--run-ignored` (or list the ignored tests and count
them) so the record's `skipped` count names them, and let the guard see the ones deliberately left
out.

## 5. The screens' tests and the browser page are skipped and the check still passes

**Where.** `crates/xtask/src/check.rs:201-204` (npm test skipped when `app/node_modules` is absent)
and `230-235` (the page's e2e skipped when the built hub is absent). Both add a `skipped` case and
return success.

**Proof.** On this desk `app/node_modules` is absent:

```
$ ls -d app/node_modules
ls: cannot access 'app/node_modules': No such file or directory
$ cargo xtask lint | tail -1
lint: clean in what ran; 1 check skipped: app/node_modules; `cargo xtask setup` installs them
```

`cargo xtask check --fast` then runs neither the screens' `vitest` suite nor
`npm --prefix app run e2e`, and exits 0.

**What it hides.** The page's browser test is, in `TESTING.md`'s words, "the only test that sees
the token in the fragment, the session cookie, the stream, the nav, and the static bundle." A
green check on a desk without `node_modules` says nothing about the page.

**Smallest honest fix.** Same as finding 2: a skip is not a pass outside `--fast`.

## 6. The npm test step is green when zero TypeScript tests run

**Where.** `crates/xtask/src/check.rs:183-200`: the step counts `. pass ` and `. fail ` lines and
records `tests/npm test, {node_passed} tests` as `passed` whenever the command exited 0 — including
`0 tests`. `.github/workflows/check.yml:192` runs `npm --prefix app test --workspaces --if-present`,
where `--if-present` silently skips a workspace with no `test` script.

**Proof.** The count is taken from the output; zero passing lines yields `passed` with a `0`
count. `app/package.json` has no root `test` script (only `check`, `lint`, `e2e`); the run depends
on the `screens` workspace keeping a `test` script. Rename or remove it and `--if-present` makes
the step pass having run nothing.

**What it hides.** A screens suite that runs no test reads as a pass, on the desk and in the
workflow step.

**Smallest honest fix.** Require a non-zero test count before recording `passed`, and drop
`--if-present` so a missing test script is an error.

## 7. A command that fails to launch is read as success

**Where.** `crates/xtask/src/check.rs:484-491` — `capture()` returns
`std::process::ExitStatus::default()` when the program cannot start.

**Proof.** `ExitStatus::default()` is a success:

```
$ cat es.rs
fn main(){ let s = std::process::ExitStatus::default(); println!("success={} code={:?}", s.success(), s.code()); }
$ rustc -O es.rs -o es.exe && ./es.exe
success=true code=Some(0)
```

So a command that cannot be spawned is treated as having exited 0. In `mutation()`
(`check.rs:333-352`) that path records `every mutant caught` and passes.

**What it hides.** A tool that cannot be launched — a broken binary, a bad interpreter — reads as
a clean run. Today this is masked by the `have`/`have_cargo` guards before each `capture`, so it is
latent, not live; it is one guard away from a false green.

**Smallest honest fix.** Return a failing status on `Err` (or propagate the error) instead of
`ExitStatus::default()`.

## 8. `have()` treats a program that starts as present

**Where.** `crates/xtask/src/run.rs:145-152` — `have()` returns `.is_ok()`, true whenever the
program starts, whatever it exits with. `have_cargo` (`run.rs:156-163`) checks success; `have` does
not.

**Proof.** By inspection: `command(program).arg("--version").status().is_ok()`. A program that
starts and exits non-zero is "present".

**What it hides.** `run::have("npm")` gates the npm and e2e steps; a broken npm is treated as
present. Low damage today (the following command's status is checked), named for completeness.

**Smallest honest fix.** Make `have` check `is_ok_and(|status| status.success())` as `have_cargo`
does.

## Suspected, tested, and NOT a hole

- **A profile or `-E` naming a binary that no longer exists.** nextest refuses it loudly:

  ```
  $ cargo nextest list --workspace -E 'not binary(zzz_no_such_binary)'
  error: operator didn't match any binary names
  error: failed to parse filterset
  ```

  So the `binary(...)` names in `.config/nextest.toml` (`heavy`, `cheap`, `ci-windows`, `card`) are
  self-checking: a renamed binary fails the run rather than silently changing what runs. The
  `test(/regex/)` clauses are not self-checking, but a regex that stops matching only makes an
  excluded test run again — over-inclusion, not a false green.
- **The profiles select nothing.** Measured: `default` 5990, `cheap` 5024, `heavy` 966, `ci` 5990,
  `ci-windows` 5976. None selects zero, so the `--no-tests=pass` hole (finding 1) is latent for
  today's profiles and live for any future or broken one.
- **`mobile.yml`** is outside the required `check` status by design (`check.yml`'s header says so);
  it is not counted here.

## What this note does not settle

- Whether a skip should fail the check outright or only outside `--fast`; the note proposes the
  latter but the owner may want the former.
- Whether the mutation check belongs on every pull request or only on `main`.
- The Vale fault itself, which is a separate task in a separate worktree.

## Questions still open

1. Should `cargo xtask check` fail on any skip, or only when `--fast` is not given?
2. Should the full check (coverage and mutation) run on every push to `main`, or on a schedule?
3. Should the ignored tests be run on the desk at all, given they need Ollama and the pinned
   `stol`?
