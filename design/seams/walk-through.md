# The walk-through seam

**Question.** How does Thread Flow get the few facts a job needs from a person without a form,
with a model that understands what the person said, at next to no model cost?

**Answer.** A small model reads and chooses, and code keeps it constrained. The walk-through is
a weave of five states in `weaves/walk-through/`, with one command, `walk`, the
`thread-flow-walk` binary of `crates/walk`. A job is data: a line that says what it is for, and
its facts, each a name, a fixed question, and a form. The model chooses the job a person's
statement asks for, among the jobs code lists, and reads every answer for the one fact asked.
Each call is one small kept prompt and one fact, with reasoning off and 100 output tokens.
Where code can list what exists (the jobs, a fact's choices, the files and folders an answer
could mean) the model picks among them, and code checks whatever comes back against the fact's
form. The card's half is the weaves seam, unchanged: a record that rests `returned` asks the
person, the answer goes back as one patch, and a record that rests `finished` shows its fields
([`weaves.md`](weaves.md)).

The requirements are `WALK-*` in [`specs/12-walk-through.md`](../../specs/12-walk-through.md).

## What the seam owns

- the weave, its cases, the leaf that runs the command, the threading, and the script that runs
  it on this device
- a job as data: the `for` line and the `wanted` list, and the two kept jobs, "add a weave
  Thread Flow runs" and "add a folder Thread Flow works in"
- the five forms and their check
- the search for the paths an answer could mean, and its bounds
- the two prompts, the settings, and the one call of the model
- the fields of the record the command reads and writes

It does not own what is done with the facts. Nothing applies them: a record that rests
`finished` holds them, and the next item is the code that reads such a record and calls the
`Settings` operation the job names. It does not own the card's side, which knows no weave by
name (`WEAVE-no-names`).

## The sides

| side | what it knows |
|---|---|
| `weaves/walk-through` | the states, the ways out, the cases, the jobs, and where the command is |
| `walk` | a record's fields, the forms, the search, the order of a run, the prompts, the settings, the cost |
| `inference` | the call, the turn, the OpenRouter profile, the wire, the reasoning setting, the JSON mode, and why a call failed |
| `stol` | how a record moves; it runs the command and takes what it prints |
| the weaves seam | how a card asks the person and patches the answer |

## What crosses

| from | to | what |
|---|---|---|
| a running weave | the command | the record, on standard input |
| the command | a running weave | the new record, on standard output, and status 0; or one line and another status |
| the command | this device's file system | the names under the folders an answer could mean, three folders deep, read and never opened |
| the command | the model's host | a prompt; then either one fact's name, question, form, and choices with the person's answer, or the jobs' names and `for` lines with the person's words; under 6,500 bytes; no reasoning, one JSON object, and at most 100 output tokens asked for |
| the model's host | the command | one JSON object, read as data and checked |

The command trusts the model to understand and for nothing else. A value is kept only when
code finds it has the form: a job that is listed, a choice that is listed, a path that is on
this device.

## The pattern each piece follows

| piece | pattern | ids |
|---|---|---|
| the command over the inference port | Ports and adapters | `WALK-model`, `WALK-key` |
| the model reads, code lists and checks | Constrained choice: pick among what exists | `WALK-reads-every`, `WALK-choose`, `WALK-candidates` |
| the form check on every value | Validation at the boundary | `WALK-forms`, `WALK-checked`, `WALK-have` |
| the recording in place of the wire | Fake | `WALK-tests` |
| the caps and the search's bounds | Bounded sizes | `WALK-wanted`, `WALK-caps`, `WALK-candidates` |
| three tries | Bounded retry | `WALK-retry` |

**Why no answer is taken by code alone.** The first walk-through took an answer by code when it
already had the form, and held a `text` or a path the model gave to the person's own words. That
kept "call it Tiny" as the name `call it Tiny`, and could never answer "the tiny one on my
desktop". Understanding is the model's part. What keeps the cost near nothing is the
constraint on each call, not a way round the model.

**Why code lists and the model picks.** A small model asked for a path may make one up. Shown
the paths that are there, it picks one or says none fits, and a path it gives is checked
against the device either way.

**Why choosing a job adds no state.** A record with no job chosen is not complete, so it rests
`returned` with a question, as a record with a fact missing does. The answer comes back to the
same command.

**Why its own transport.** The server's transport over HTTP belongs to the hub: it tells the
network log of each request and reads which run it serves. The command runs once for each
answer, outside the hub, so it holds the least one: one client, one longest wait, no redirect.
The call, the profile, the wire's shape, the usage, and the failure's kind are the inference
part's, reused whole.

**Why three tries with no wait between.** Thread Flow has no retry for a model call to follow:
a character's run fails on the first failed call. The command tries a call three times when the
inference part says trying again may answer, and waits for nothing between, since a person is
waiting for the next question.

**Why the reasoning setting has no quirk.** The inference part writes `reasoning` and the JSON
mode whenever a call states them, for any host. A profile's quirks do not yet say which hosts
take them, so a caller states them only for a host that does; the walk-through states them for
OpenRouter alone.

## What nobody has verified

- The command has never called a real model. The two prompts, the 100 output tokens, `effort`
  `none`, the JSON mode, and the model the settings name are unproved together. OpenRouter's
  documents say `effort` `none` turns reasoning off and that the model takes `reasoning` and
  `response_format`; whether this model obeys, and whether it rejects `none`, is not shown.
- Whether a small model picks the right job and the right candidate, and gives `Tiny` for
  "call it Tiny", is not shown.
- The cost of a walk-through is worked out from the prompts' sizes and the price, not measured.
- Nothing applies the facts a record gathers.
- Nothing tells the command the folders Thread Flow works in: the variable is read, and nothing
  sets it.
- A weave Thread Flow starts gets the hub's environment. Whether the key and the home folder
  reach the command that way on a person's device is not shown.
