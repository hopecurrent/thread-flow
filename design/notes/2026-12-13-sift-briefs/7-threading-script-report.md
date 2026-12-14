---
date: 2026-12-13
state: ready
size: S
blocked-by: [1, 2, 3, 4, 5, 6]
waits-on: [the owner's key, for the paid run only; the owner's thirty ideas]
touches: [sift/threading.json, sift/scripts/try-sift, sift/test/sift, sift/ideas.example.txt]
---

# 7. The threading, `scripts/try-sift`, and the trial's report

## What to build

**`threading.json`**: the weave, a port, the file the records are kept in, `STOL_TOKEN`, and an
adapter that appends every event to a file. `shape`, `prove`, `land` and `withdraw` are
stand-ins that print the record unchanged and say on stderr that they are stand-ins: the trial
ends at `shaping`.

**`test/sift`**: the weave end to end under a stol, with the stand-in for the model, on three
made-up ideas: one whose readings agree, one with a belief a kept decision settles, one with a
belief nothing settles.

**`scripts/try-sift <file>`**: the one thing the owner runs. `<file>` holds one idea a
paragraph. It builds stol if it is not built, starts it, posts each idea in order, waits until no
record is in a state with a command, and prints the report. It asks nothing. `SIFT_CAP`, US
dollars, default 0.50, is the most the run may spend, held before every call as the design
loop's daily limit is. A builder proves it with the stand-in and never starts the paid run.

**The report**, plain text, for each idea: its parts, with kind, about and where each rests; its
beliefs, each with how it was settled (a decision, the owner, an assumption) or that it waits;
what merged into what. Then the counts the plan asks for:

- beliefs settled with no owner, of all beliefs, for ideas 1 to 10, 11 to 20 and 21 to 30;
- parts that merged, and the heaviest parts;
- calls and cost, by command.

To answer a waiting belief the owner runs `scripts/try-sift answer <id> <A|B|neither>`.

## Done when

- `test/sift` passes with no model asked.
- `scripts/try-sift ideas.example.txt` with the stand-in prints the report.
- A run that would pass `SIFT_CAP` stops before the call and says so.
