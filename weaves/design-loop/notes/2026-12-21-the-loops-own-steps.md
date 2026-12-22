# The design loop's own steps

Written 2026-12-21. These are the loop's own words, kept with the loop (ADR 0033). They were
stated in the app's note `design/notes/2026-12-21-driving-the-app.md` when that note proposed how
an agent drives the app and proves what it did; the steps themselves are the loop's, so they live
here, and the app's note points back to this file. The loop's behaviour is `design-loop.stol.json`;
this note only says the run in words.

## The eight steps of a run

A run reads, in order:

1. what the person said — the sentence sent as a statement;
2. the card drafted, with its title, brief and weave `design-loop`;
3. the card made ready — the person gives it to the loop;
4. the weave started;
5. the record's rungs — the loop's own checks running over the issue;
6. the branch;
7. the change landed or discarded;
8. the person's answer — accepted, or sent back with reasons.

`2026-12-18-design-loop-in-thread-flow.md` step 9 names the same run in rung words:
`reading-angles > drafting-issue > mechanical > reading-issue > reading-guidelines > checking-scope
> clean > ready`.

## The loop's own checks

The checks are the loop's rungs after the issue is drafted, all in `design-loop.stol.json`:

- `mechanical` — the free checks, no model: words, fields and size. A statement that names no file
  is refused here (check 4), and the record rests `sent-back`.
- `reading-issue` — a small model reads the issue alone and may refuse it.
- `reading-guidelines` — the issue is held to the guidelines its words choose.
- `checking-scope` — the issue is held to a summary of each file it touches; with no repository or
  no such file, its `scope` says the code was not read.

Each check is a leaf under `leaves/`, and its reasons are Vale and CUE rules under `mechanical/`
and the prompts under `prompts/`.
