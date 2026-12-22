# How a wave of tasks is run

Written 2026-12-21. It records how a batch of small tasks is handed to subagents on
this desk: what the orchestrator uses, what a subagent gets, and where it stops.
`specs` stays normative; this note describes a working method, not a requirement.

## Who runs what

The orchestrator (the session the owner talks to) plans the wave, splits the work
into tasks, checks every child's report against the tree and the pull requests, and
makes the merges. It runs on the same model as the children: DeepSeek V4.1 Flash, the
agent config's `model.default` (`deepseek/deepseek-v4.1-flash`, provider `openrouter`).

Flash is the default for the orchestrator as well as for each task, which is the owner's
call of 2026-12-21. Planning a wave of small, self-contained tasks is mostly reading a
report and holding it against the tree, and that does not need a stronger model. When a
wave does need one — a failure that has to be diagnosed rather than re-dispatched, or a
plan that does not split cleanly — the session is switched to DeepSeek V4 Pro
(`deepseek/deepseek-v4-pro-0813`) for that turn, and switched back after. Once in a long
while is the rate; a wave's worth of tasks does not earn it.

This corrects what this note said when it was written. It had the orchestrator on Pro and
the children pinned to `flash-1017` under `delegation.model`. The config holds no
`delegation.model`, so the children take `model.default`; and no pin is needed while that
is Flash. The dated ids do rotate, so a child that dies in about ten seconds with a 404
means the id is stale and must be re-read before re-dispatching.

## Keep the model's prefix still, so the cache holds

The system prompt and the tool list are re-sent on every turn of every run, so they are
where most of a run's cost sits, and the cache is what makes them cheap. DeepSeek's
context caching is automatic and on disk: there is no write fee, and a hit on
`deepseek-flash` costs about $0.006 per million tokens against $0.30 on a miss at peak.
A hit must match a whole prefix *unit*, so what stands at the front of a request must not
move — the same system prompt, the same tools, the same order, and nothing that changes on
every run (a date, a run id, a reformatted tool list) anywhere near the front. Everything
that changes goes last.

That discipline is worth more than a stronger model, and it holds for the orchestrator as
much as for a child.

Anthropic and OpenAI cache the other way round: a write costs 1.25 times the input (or
twice, for an hour's life) and the entry expires in five minutes, thirty minutes, or an
hour. There, the same prefix discipline still applies, but the cache pays only when the
requests come close together — which is why "my prompt always caches" is not, by itself, a
reason to prefer a stronger model.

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
`weaves/design-loop/notes/2026-12-18-first-loop-tasks.md`, and `LANES.md` points at it. When a task closes,
the result goes into that note's Results section with its commit and pull request
number. The main checkout stays at `origin/main`; every edit, code or docs, travels
through a worktree and a pull request.
