# LOUD: checks that cannot fail

Worktree `D:/hopecurrent/wt/tf-loud`, branch `work/loud`, cut from `origin/main` (467ed51).
Fixing the three worst findings of `design/notes/2026-12-21-checks-that-cannot-fail.md`
(pull request #124, branch `work/vacuous`) plus the `capture()` extra. The note is not on `main`;
it was read with `git show origin/work/vacuous:design/notes/2026-12-21-checks-that-cannot-fail.md`.

Findings fixed: **1** (`--no-tests=pass`), **2** (a skipped lint tool passes), **3** (`--fast`
skips coverage and mutation, and nothing runs the full check), **7** (`capture()` returns success
on a failed launch). Findings **4, 5, 6, 8** are named, not fixed (out of scope).

Desk facts: `cargo` 1.99.1, `cargo-nextest` 0.9.152, `cargo-mutants` 27.1.0, `cargo-llvm-cov`
0.9.4, `jscpd`/`shfmt`/`shellcheck` present, `app/node_modules` absent, no `v*` release tags,
Node v24.20.0. `CARGO_TARGET_DIR` inside the worktree; `RUSTC_WRAPPER=D:/hopecurrent/tools/bin/weave/sccache`.

## What changed

- `crates/xtask/src/check.rs`
  - finding 1: the Rust test step runs `cargo nextest run --workspace --no-tests=fail` (was `=pass`).
  - finding 2: `lint()` fails the check when a lint tool was skipped and not named by
    `--allow-skip TOOL` (repeatable). `check()` parses `--allow-skip`.
  - finding 3: `check()` gains `--mutation-only`, which runs just the mutation step (the
    pipeline's per-pull-request job).
  - finding 7: `capture()` returns `failed_status()` (not `ExitStatus::default()`) on a failed
    launch; `failed_status()` is `from_raw(1<<8)` on unix, `from_raw(1)` on windows.
  - two unit tests: `allow_skip_names_the_skips_the_run_accepts`, `a_failed_launch_is_not_success`.
- `crates/xtask/src/main.rs`: the usage line names the new flags.
- `.github/workflows/check.yml`: a new `full` job (finding 3) folded into the required `check`
  status; header updated.
- `TESTING.md`: the `full` job described.

## Baseline (before any change)

`cargo xtask lint` (desk) — the skip passes, exit 0:

```
lint: clean in what ran; 1 check skipped: app/node_modules; `cargo xtask setup` installs them
$ echo $?      # 0
```

## Finding 1 — zero tests must fail

The mechanism (the flag the check passes), `-E 'test(zzz_no_such_test_zzz)'` selects nothing:

```
$ cargo nextest run --workspace -E 'test(zzz_no_such_test_zzz)' --no-tests=pass   # OLD
exit=0
$ cargo nextest run --workspace -E 'test(zzz_no_such_test_zzz)' --no-tests=fail   # NEW
exit=4
$ cargo nextest run --workspace -E 'test(zzz_no_such_test_zzz)'                   # default auto
exit=4
```

End-to-end — the check with a profile that selects nothing (a temporary `[profile.empty]` was
appended to `.config/nextest.toml`, run, then reverted; `--allow-skip` is used so the run reaches
the test step):

```
$ NEXTEST_PROFILE=empty cargo xtask check --fast --allow-skip app/node_modules
error: no tests to run
record: 2026-12-22T04:14:45Z, Windows, commit 467ed51, tree changed, tests failed: 2 passed, 0 failed
exit=1
```

**FAIL** (before the fix, `--no-tests=pass`, this run exited 0). **PASS** — a selection that has
tests is unaffected:

```
$ cargo nextest run -p xtask -E 'test(allow_skip_names_the_skips_the_run_accepts)' --no-tests=fail
Summary [ 0.008s] 1 test run: 1 passed, 141 skipped
exit=0
```

## Finding 2 — a skip that was not asked for cannot pass

**FAIL** — the desk skips `app/node_modules`; with no allowance the check fails at lint:

```
$ cargo xtask check --fast
lint: clean in what ran; 1 check skipped: app/node_modules; `cargo xtask setup` installs them
   skipped: app/node_modules is not installed; cargo xtask setup
lint: skipped 1 without being allowed: app/node_modules; a skip that was not asked for cannot pass. Name it deliberately with `--allow-skip <tool>` to accept it.
record: 2026-12-22T04:16:50Z, Windows, commit 467ed51, tree changed, lint failed
exit=1
```

**PASS** — the skip named deliberately; the lint gate passes and the run reaches the tests (which
then hit the desk's known faults, see below):

```
$ cargo xtask check --fast --allow-skip app/node_modules
lint: clean in what ran; 1 check skipped: app/node_modules; `cargo xtask setup` installs them
record: 2026-12-22T04:17:12Z, Windows, commit 467ed51, tree changed, tests failed: 1845 passed, 2 failed
exit=1
```

`cargo xtask lint` itself is unchanged (informational, exit 0): the check is the gate. In CI,
where `cargo xtask setup` installs the tools, no skip occurs, so `cargo xtask check --fast` passes
with no `--allow-skip`; the macOS leg's `grep skipped="0"` guard stays as a second net.

## Finding 3 — the mutation check gates a merge

A temporary probe in `crates/domain` (`pub fn double(x: i32) -> i32 { x * 2 }`, wired into
`lib.rs`, `git add -N` so it appears in the diff; reverted after). `cargo xtask check
--mutation-only` is what the new `full` job runs on a pull request.

**FAIL** — a test that does not exercise the change (`double(2) == 4` lets `*`→`+` survive):

```
$ cargo xtask check --mutation-only
Found 5 mutants to test
ok       Unmutated baseline in 7s build + 2s test
MISSED   crates/domain/src/loud_probe.rs:8:7: replace * with + in double in 3s build + 2s test
5 mutants tested in 39s: 1 missed, 4 caught
record: ... mutation failed: a mutant survived or timed out
exit=1
```

**PASS** — a test that catches it (`double(3) == 6`):

```
$ cargo xtask check --mutation-only
Found 5 mutants to test
ok       Unmutated baseline in 4s build + 2s test
5 mutants tested in 35s: 5 caught
record: ... mutation: every mutant caught
exit=0
```

**Where it runs, and why.** The mutation check must compare against a base, so it only means
something on a branch (on `main`, `git merge-base HEAD origin/main` is `HEAD`, the diff is empty,
and it passes vacuously). It is the one check that catches a test that passes without exercising
the change — exactly what should gate a merge — so the new `full` job runs it on **every pull
request**, over the **changed lines only** (`--in-diff`), which bounds the cost to the diff, and
folds it into the required `check` status. Coverage is a whole-workspace measurement the code
itself calls "a view, not a gate", so the `full` job runs the **full check on a push to `main`**,
once per merge. **Cost:** on this desk 5 mutants took ~35–39s (build + test per mutant); a
pull request's changed lines scale the mutant count, so a small PR is a few minutes and the job's
`timeout-minutes: 40` is the ceiling. No new step is added to the `system` legs, so the existing
pull-request runs are unchanged.

## Finding 7 — a failed launch must not read as success

```
OLD capture() on a failed launch: success=true code=Some(0)     # ExitStatus::default()
NEW capture() on a failed launch: success=false code=Some(1)    # failed_status()
```

Unit test `a_failed_launch_is_not_success` asserts `!status.success()` and `code() == Some(1)`.

## Acceptance

- **`cargo xtask check --fast` on this desk, before-and-after.** Before (equivalently, after with
  the skip allowed): `record: ... tests failed: 1845 passed, 2 failed` — lint passed with the
  skip. After (no allowance): `record: ... lint failed` — the skip fails the check. The desk's
  `check --fast` cannot be green: it stops on the known `accept` fault (Node v24.20 `ncrypto`).
- **`cargo xtask test server service testkit`** stops at the first failing program, the known
  `thread-flow-server::accept` fault (exit 101). All 24 failures across the three crates are the
  known ones — `accept` 1, `disk` 4, `files_contract` 7, `runner` 12 — and nothing else; the
  change touches no server/service/testkit code, so it is no worse than `main`.
- **Final `cargo xtask lint` line:** `lint: clean in what ran; 1 check skipped: app/node_modules;
  `cargo xtask setup` installs them` (exit 0).
- **Unit tests:** `cargo nextest run -p xtask -E 'test(allow_skip_names_the_skips_the_run_accepts)
  or test(a_failed_launch_is_not_success)'` → 2 passed.

## Not done

- Findings 4 (ignored tests), 5 (screens/e2e skips), 6 (npm zero tests), 8 (`have()`), and the
  Vale fault (PR #125) are named, not fixed.
- The desk's known failures are left as they are.
- No GitHub workflow job was re-run.
