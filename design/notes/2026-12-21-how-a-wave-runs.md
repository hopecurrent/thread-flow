# How a wave of tasks is run

Written 2026-12-21. It records how a batch of small tasks is handed to subagents on
this desk: what the orchestrator uses, what a subagent gets, and where it stops.
`specs` stays normative; this note describes a working method, not a requirement.

## Who runs what

The orchestrator (the session the owner talks to) plans the wave, splits the work
into tasks, checks every child's report against the tree and the pull requests, and
makes the merges. It runs on the stronger model, DeepSeek V4 Pro
(`deepseek/deepseek-v4-pro-0813` in the agent config (config.yaml), `model.default`).

Each task runs on a subagent on the cheap model, DeepSeek V4.1 Flash
(`deepseek/deepseek-v4.1-flash-1017`, pinned in the agent config (config.yaml) under
`delegation.model`, provider `openrouter`). The flash pin is the one that answers
reliably through OpenRouter's guardrails; the dated ids rotate, so when a child dies
in about ten seconds with a 404 the pin is stale and the id must be re-read from the
models list before re-dispatching.

## One call per wave

A wave is sent as one `delegate_task` call that carries every task in it, so the
children start together. Sending one task per call, waiting for it, then sending the
next turns a wave into a queue and wastes the point of cheap parallel workers.
`delegate_task(action='list')` shows the live children; the wave's next wave starts
only after the orchestrator has audited this one.

## What each task says

A task is self-contained enough for a cheap model to finish without asking:

- the repo and its canonical checkout (`D:/hopecurrent/thread-flow`), and the
  worktree it works in (`D:/hopecurrent/wt/tf-<task>` on a `work/<task>` branch cut
  from current `origin/main`); never the main checkout, which receives only merges;
- its size (XXS, XS, S), its lane, and the spec ids or note ids it must obey;
- the exact files and tests to read;
- for a verify task, the words "verify or name the gap": find the existing test that
  proves the behaviour, or report precisely what is missing and stop — do not
  implement the fix in a verify task;
- a mechanical acceptance: the command to run and what passing looks like;
- the report shape: what changed (commit hash, branch, pull request number), the
  acceptance output, and anything left;
- what it must not do: no merges, no edits to the main checkout, no skipping hooks,
  no invented file contents.

A task that finishes green commits, pushes its `work/<task>` branch, and opens a pull
request against `main`. A task that cannot finish stops and reports the gap and the
exact error; it does not paper over it.

## Merges, and the pre-approval

The owner pre-approves merges when the pipeline is green: `approvals.unattended_mode:
approve` is set in the agent config, so a child or a delegation-result turn may call
`gh pr merge --merge` without waiting for a present turn. The rule is unchanged
otherwise: read the diff against the specs, run the tests the branch touches in a
worktree, check `gh pr checks`, merge only when everything is green, and never merge
a red pull request — report it instead.

## Audit before believing

A child's report is a claim. Before a task is called done, the orchestrator checks:
the commit exists on the branch (`git log`), the pull request exists and its checks
say what the child said (`gh pr view`), the acceptance command was actually run if
the task required one, and the task's own note or lane row was updated. Only the
tasks that failed are re-dispatched, on the corrected pin or with a sharper task
text — never the whole wave.

## Where the state is written

The wave's plan is a dated note in `design/notes/`, the same as
`2026-12-18-first-loop-tasks.md`, and `LANES.md` points at it. When a task closes,
the result goes into that note's Results section with its commit and pull request
number. The main checkout stays at `origin/main`; every edit, code or docs, travels
through a worktree and a pull request.
