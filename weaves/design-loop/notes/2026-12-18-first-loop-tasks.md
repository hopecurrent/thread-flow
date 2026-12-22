# The first design loop: tasks

For the session that builds the first working design loop: thread-flow developing
itself on the local GPU, with weave-design-loop as the weave in front. It breaks the
work into tasks sized XXS and XS, ordered in waves, each self-contained so a cheap
model can take one against the specs. It resolves when the path in
[`2026-12-15-mvp.md`](../../../design/notes/2026-12-15-mvp.md) has run once on `gpt-oss:20b` served by
Ollama on this desk, with weave-design-loop as the weave.

## Verified done on main (do not redo; verify only if a task says so)

- `every-system`: the tree and pipeline on macOS, Linux and Windows (#71).
- `weave-settings`: a started weave gets its settings as environment (`WEAVE-start-env`,
  `supervisor.rs`), the threading file under the data folder (`WEAVE-threading`,
  `threading.rs`), and a `PATH` with the tools.
- `weave-proposed`: a character proposes a weave with `add-weave`; the program checks it
  with the pinned `stol`; the person is asked, and only a yes adds it.
- The local model works in the app: warm-up (`DOOR-warm`), streaming (`DOOR-stream`,
  `INF-stream`), context budgeting to what Ollama really reads (`DOOR-reads`), 30-minute
  keep-alive in the Ollama profile, and the card maker's last request
  (`CORE-maker-last`), each measured 2026-12-17 in
  [`2026-12-17-local-model.md`](../../../design/notes/2026-12-17-local-model.md).
- The person sees the change a branch makes, accepting a folder just added works, and a
  long gate no longer leaves a finished run stuck.
- The key in the env file, character self-knowledge (`RUN-*`), the look-up tool (#79),
  and low reasoning effort to the wire.

## The desk, ready (ops, done 2026-12-18)

- Ollama on Windows, GPU (RTX 5080), `OLLAMA_HOST=0.0.0.0`, models on `D:\ollama\models`,
  `gpt-oss:20b` (13 GB) and `gemma4:12b` (8 GB) pulled.
- `tools/ollama-relay` runs both sides (`relay.py inside` in WSL, `outside` on Windows),
  so containers on the podman bridge reach Ollama with no firewall rule.
- `weave-design-loop` builds (`design-loop` image) and its tests pass (41 + 3), and a
  real statement ran the rungs `reading-angles` and `drafting-issue` on `gpt-oss:20b`
  through the relay.
- thread-flow release builds on Windows (`target/release`); `gh` is ready (mistysunset).

## The tasks

A lane a task comes from is named. `cargo xtask test` on this machine is Windows.

### Wave 1, in parallel: checks and merges, everything independent

| # | size | lane | task |
|---|---|---|---|
| T1 | XS | card-maker-finishes | Port `crates/server/tests/card_with_ollama.rs` to Windows. It and `tests/common` use `std::os::unix`, `fs::Permissions::from_mode`, `OsStr::from_bytes`, and a `common::env_file` that Windows lacks. Replace each with what already runs on Windows (the other tests do): take every Unix-only call out of this file and its shared helpers, and make the Ollama model address read from the environment as `THREAD_FLOW_OLLAMA_MODEL`, defaulting to `ollama/gpt-oss:20b`. Rebase the branch `fix/the-card-maker-finishes` on `main`. Do NOT run the ignored test (wave 2 runs it). Acceptance: `cargo test -p thread-flow-server --test card_with_ollama` compiles and the non-ignored shell passes. |
| T2 | XXS | first-design-loop | Verify `WEAVE-start-env` gives a weave the names design-loop reads, and write the test that would fail if not. Read `crates/server/src/supervisor.rs` (the start around line 574) and `crates/server/tests/supervisor.rs`. design-loop reads `OPENROUTER_URL`, `DESIGN_LOOP_MODEL`, `DESIGN_LOOP_REASONING`, `DESIGN_LOOP_SERVICE`, `DESIGN_LOOP_DATA` from the environment; check that each typed setting's name lands as that exact environment name, secrets from the key store included. If yes, add a test that pins it (a weave with those five settings, started, and the process's environment asserted). If no, name the gap in the report and stop; the fix is not this task. |
| T3 | XXS | first-design-loop (mvp piece 7) | Verify a character's own commit is not taken for a merge, or name the gap. Read `crates/server/tests/folder_merge.rs` and `crates/service/src/` for the accept path. Accepted change: the folder's branch moves, the character's own commit is not merged in place of the change. Report which test proves it, or write the smallest test that would fail without it. |
| T4 | XS | first-design-loop (mvp piece 4) | Verify a weave record that rests `finished` becomes the card's work, whole; or name the gap. Read `crates/server/src/weave_runs.rs`, `crates/service/src/weaves.rs` and `weave_view.rs`, and `crates/server/tests/weave_runs.rs` (1471 lines). What the person typed is not cut short and not hand-copied. If a test already proves it, name it; else write the smallest test over a fake weave that proves the resting record reaches the card as its work, or report precisely what is missing so a later task writes it. |
| T5 | XS | job-asks-a-character | Merge `origin/feat/a-character-for-jobs` (a job character, Keeper, on the model on this device, `CHAR-job`). Review the one commit against `specs/13-model-door.md` and `specs/06-resources.md`, run the character's tests (`cargo xtask test service server`), and if green merge to `main` and push. If red, fix or report. |
| T6 | XS | working-memory | Merge `origin/feat/a-session-keeps-summary-and-memory` (`RUN-summary`, `RUN-memory-card`) against `specs/03-service.md` `RUN-blocks`. Same bar: review, `cargo xtask test service server`, merge when green. |

### Wave 2, after T1

| # | size | lane | task |
|---|---|---|---|
| T7 | XS | card-maker-finishes, local-model | One full run of the Ollama card-maker test. With Ollama running and the branch merged (T1): `cargo nextest run -p thread-flow-server --test card_with_ollama --run-ignored only --test-threads 1 --no-capture`. Twenty card-makes at temperature 0 (level 1). Record each run's seconds and whether the answer was in shape. Acceptance: no wrong-shape answer, every card made under 60 seconds. Write the results into [`2026-12-17-local-model.md`](../../../design/notes/2026-12-17-local-model.md) under a dated results section. |

### Wave 3, after T2 and T4

| # | size | lane | task |
|---|---|---|---|
| T8 | XS | first-design-loop piece 3 (integration, no app) | Write the weave file settings for design-loop as a documented runbook: the `design-loop.stol.json` path, the port, and the settings names and values thread-flow must hold — `DESIGN_LOOP_SERVICE=plain`, `OPENROUTER_URL` (the relayed Ollama `/v1`), `DESIGN_LOOP_MODEL=gpt-oss:20b`, `DESIGN_LOOP_REASONING=low`, `DESIGN_LOOP_DATA` in the data folder — plus the ordering the threading file needs. Put it in `2026-12-18-design-loop-in-thread-flow.md` in thread-flow. Everything in it must be checked against `crates/server/src/supervisor.rs` and weave-design-loop's README "Run by Thread Flow", never from memory. Output is the note only; no code. |

### Wave 4, after T8 and the owner is back (needs the app and the owner's yes)

| # | size | lane | task |
|---|---|---|---|
| T9 | S | first-design-loop, level 3 | The path once in `cargo xtask live --tape` on this desk: add design-loop by the settings of T8, clone the `coder` character onto `gpt-oss:20b`, type one sentence about a folder, read the checked issue the loop makes, say do it, watch the character edit on its branch, and accept the change. Keep the tape. Acceptance: the path ends with an accepted change and the run is recorded. The path's pieces 2 and 3 (weave asks the door; the door's address given) must hold for the local model — if T2 or T4 found a gap, that gap is fixed first. |

## After the path has run (not before)

- design-loop: the scope check reads the folder, and says when it did not check (the mvp
  note's "comes first after the path has run").
- design-loop: pi as the coding agent within hard limits, opening the pull request
  (weave-design-loop briefs 27 to 29) — needs the owner's fine-grained GitHub token.
- The ten-issue cost measurement and the five-model comparison (weave-design-loop
  briefs 6, 23, 34).
- weave-tells, the core's lock off the network, walk-through door, secrets scrubbed:
  the lanes named in [`2026-12-15-mvp.md`](../../../design/notes/2026-12-15-mvp.md) "Paused"; none blocks the path.

## How a task is run

One worktree per task under `wt/`, from `main` after the wave-1 merges. A task is done
when its acceptance holds and `cargo xtask test` for the parts it touched is green; the
full `cargo xtask check` runs once when the waves close. State lives on disk: write what
the task finished, its results, and the next step into this note's task when it closes.

## Results

### Wave 1, batch A (dispatched 2026-12-20 01:50 UTC)

T1 — done. Ported card_with_ollama.rs and tests/common to Windows:
Unix-only calls gated with `#[cfg(unix)]`; MODEL default set to gpt-oss:20b.
Compiles and passes on Windows (6 ignored, 0 failed). Commit 6601ded on
origin/work/task-t1.

T2 — re-dispatched on corrected model pin (see below).

T3 — done, no gap. The safe behaviour already holds on main: when a character's
own commit lands on the card's branch and the person accepts, the merge lands
on the folder's branch, and the poller does NOT keep the character's own commit
as a merge entry. Existing tests in outside.rs and folder_merge.rs already lock
it; one new locking test added (a2de47d on origin/work/task-t3), mutation-proven.

T4 — re-dispatched.

T5 — reviewed, not merged. PR #90 (feat/a-character-for-jobs) is faithful to
specs (DOOR-job, CHAR-job). All 4 CI checks green. PR-scoped tests (model_door,
registry) pass; full service suite passes. Blocked from merge for two reasons:
(a) `gh pr merge` refused in unattended turn (needs owner presence or
unattended_mode config); (b) `cargo xtask test service server` exits 101 locally
due to desk-environment failures that reproduce identically on main — the
sandbox gate crashes node.exe v24.20 (ncrypto::CSPRNG assertion), 4 symlink
privilege failures, 7 files_contract symlink failures, 9 runner node crashes.
Merge-ready (owner action: gh pr merge 90 --merge, or set unattended_mode and
re-run).

T6 — reviewed, not merged (same unattended-write block as T5). PR #91 (feat/a-session-keeps-summary-and-memory, RUN-summary, RUN-memory-card) is faithful to specs; all 4 CI green; PR-scoped tests + full service suite green. Environment failures same as T5. Merge-ready (owner: gh pr merge 91 --merge).

### Wave 1, batch B (dispatched 2026-12-20 01:52 UTC, new pin)

T2 — done, no gap. A weave's settings land as env vars named exactly what the weave wrote, verbatim — no prefix, transform, or casing change. All six design-loop names (DESIGN_LOOP_SERVICE, OPENROUTER_URL, DESIGN_LOOP_MODEL, DESIGN_LOOP_REASONING, DESIGN_LOOP_DATA, STOL_TOKEN) confirmed to pass through from WeaveBody → supervisor env(). Test added (e741d87 on origin/work/task-t2), 68/68 supervisor tests pass.

T4 — done, no gap, no code changes. The existing test `weave_first_task_the_doer_starts_with_the_whole_issue` (crates/service/tests/weave_first.rs:444) already proves a resting finished record's content reaches the card's run whole (4KB body, uncut). Two minor edge observations noted (kept-reading gap on store-failure, unescaped TASK marks) — not mvp-blocking.

T6 — status unchanged (see above).

### Model pin (fixed)

The original delegation pin deepseek/deepseek-v4.1-flash-1214 was blocked by
OpenRouter guardrails (58 endpoints excluded; model superseded upstream). The
live flash model is deepseek/deepseek-v4.1-flash-1017 (prompt $0.098/M, 1M ctx).
Delegation model repinned in the agent config (`delegation.model`).

### Wave 2

T7 — done. 120 card-makes on gpt-oss:20b: fast (116/120 under 11s, worst 21.9s), all outputs in schema. But only 6/20 code-changing wishes produced a ready card; the cause is not the model but a Windows runtime bug: `DiskFiles::resolve` in `crates/server/src/disk.rs` fails canonicalizing `\\?\D:` as a bare component, so every `ls`/`find`/`grep` tool call errors. The model, seeing repeated tool failures, asks clarifying questions instead. 4/6 promises pass 20/20 (the text-only ones). Full logs under `%TEMP%`.

### T7a — Windows folder-walk fix (XS)

Done, no code change needed. The bug T7 hit was already fixed on main
(commits 5d94cc0 + a819ccf in disk.rs). The branch T7 tested on
(origin/fix/the-card-maker-finishes) predates the fix. Re-run on main
with corrected base: 5/6 promises pass. The remaining failure
(case_1_code, code-changing wish) is model behavior — gpt-oss:20b asks a
clarifying question instead of drafting, and never attempts a file tool.
Level-1 bar: 4/6 text-only promises pass 20/20, fast, no wrong shapes.
The code-changing promise needs either a coding-capable model or a
refined prompt. A second unrelated gap was found: verbatim working
folders break `starts_with` checks in `permissions::inside` — not
blocking today but worth tracking.

### Wave 3

T8 — done. Wrote `2026-12-18-design-loop-in-thread-flow.md` (352 lines):
a runbook to register design-loop as a weave with every name traced to source.
Key finding: the Settings screen offers 3 setting rows, so the 5-setting design-loop
must be added via programmatic `add-weave` intent, documented. Two placement options:
hub inside the design-loop container (reachable via the podman bridge gateway on port 11434),
or bare macOS/Linux (hub starts stol natively on a machine scripts/setup knows).

### Wave 4

T9 — waiting on owner + app. The path: add design-loop per T8's runbook, clone coder
onto gpt-oss:20b, send one sentence, watch it through the loop to an accepted change.

### Desk environment findings (2026-12-20)

Node v24.20.0 dev-build (shipped by npm ci) crashes in the Anthropic sandbox
runtime under ncrypto::CSPRNG(nullptr, 0) assertion on this desk, blocking
accept.rs gate test and runner.rs script-run tests. disk.rs and
files_contract.rs fail on symlink privilege. None affect main code; all
reproduce on unmodified main. Fixes: a released Node build, symlink privilege,
or run affected tests under WSL.
