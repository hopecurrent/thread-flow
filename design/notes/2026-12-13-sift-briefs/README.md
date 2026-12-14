# The briefs of sift's first trial

Written 2026-12-13. The plan is `../2026-12-13-a-machine-for-ideas.md`; the weave is
`../2026-12-12-weaves/sift.stol.json`. One file for each piece of work, each S or smaller. The
owner keeps these for the loop to build; nothing here is built.

A builder reads the plan, then this file, then its brief, then the design loop's `leaves/` and
`lib/ask-model` as the pattern for a command and for a model call.

| brief | what | size | waits on |
|---|---|---|---|
| 1 | `read`: one reading of an idea | S | nothing |
| 2 | `fan` and `children`: copies out, and the count still out | XS | nothing |
| 3 | `compare` and `split`: parts and beliefs from the readings | S | 1, 2, 5 |
| 4 | `settle`, `assume` and `apply`: a belief against the kept decisions | S | nothing |
| 5 | `route`: sort among a state's own ways out | S | nothing |
| 6 | `match` and `merge`: a like part gains weight | S | nothing |
| 7 | the threading, `scripts/try-sift`, and the trial's report | S | 1 to 6; its paid run, the owner's key |
| 8 | a conflict becomes a field: `mark`, conflicts kept, decisions with a condition | S | 4, 7 |
| 9 | the model adapter: `adapter/ask`, behind the contract of `lib/ask` | S | 7; its paid run, the owner's key |
| 10 | the task at hand: what the owner wants most now moves first | S | 8 |

## Where it is built

Not settled: thread-flow, stol's examples, or a repository of its own (the plan, "What this note
does not settle"). The briefs write paths from a folder `sift/`; the owner names where that is.

## What every command shares

**The record.** Every record carries `is` (`idea`, `reading`, `belief` or `part`) and, but for an
idea, `parent`, the ID of the record it was made from. A part also carries `kind`, `about`,
`weight` (1 when made) and `beliefs_open`. `says.trace` in the weave names these, so every event
carries them.

**A command** is one file in `sift/leaves/`, handed the record on stdin. It says at its top its
stdin, stdout, exit and settings. A `take` prints the whole record with its own fields added and
nothing else changed. Exit 0 is done; any other status is failed.

**The stol.** A command that posts or patches reads the stol's address from `SIFT_STOL` and its
token from `STOL_TOKEN`. No address is written in a file.

**A model** is asked only through `sift/lib/ask`, with the contract of `weave-code`'s `lib/ask`:
one JSON request on stdin (`model`, the NAME of a setting; `system`; `user`; `max_out`; `schema`),
the reply on stdout, exit 0 answered, 3 wait, any other failed. On 3 a `take` prints the record
with `result` set to `waiting`. The tests set `SIFT_ASK` to a stand-in; no test asks a model.
`SIFT_READ_MODEL` is the model that reads; `SIFT_DECIDER_MODEL` is the decider, with thinking
off.

**Kept data** is under `SIFT_DATA`: `examples/<state>.jsonl`, one kept output a line;
`decisions/<id>.json`, one settled belief a file.

**A test** for each command is `sift/test/<command>`: the command alone, a record on its stdin,
the stand-in for the model, and where it posts, a stand-in that writes each post to a file.

## Built, 2026-12-13

Briefs 1 to 7 are built in `workers/sift/`, on stand-ins: no model has been asked. Brief 8 is not
built. What stol did differently from what these briefs assumed is in that folder's `README.md`:
a command is not told its record's ID, so every record carries a `key`; `GET /records` does not
filter by a field; a record cannot be patched while its own command runs.
