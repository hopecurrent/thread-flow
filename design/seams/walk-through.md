# The walk-through seam

**Question.** How does Thread Flow get the few facts a job needs from a person without a form,
with a model that understands what the person said, at next to no model cost?

**Answer.** A small model reads and chooses, and code keeps it constrained, as
[`design/policies/models.md`](../policies/models.md) has it: reading is slot filling, asking is
elicitation, and a fact here is the policy's slot. The walk-through is a weave of six states in
`weaves/walk-through/`, with one command, `walk`, the `thread-flow-walk` binary of `crates/walk`. A
job is data: a line that says what it is for, and its facts, each a name, a question, a description,
an example, and a form. The model chooses the job a person's statement asks for, among the jobs code
lists, and reads the statement and every answer for all of the job's facts at once, so one answer
may fill several, correct an earlier one, leave one out, or stop the walk. Each call is one small
kept prompt and one job's facts, with reasoning off and 300 output tokens. Where code can list what
exists (the jobs, a fact's choices, the places to look, the files and folders there) the model picks
among them, and code checks whatever comes back before it is kept. Code builds every question, the
one after a miss with more help than the one before, and stops asking after a fixed number. The
card's half is the weaves seam, unchanged: a record that rests `returned` asks the person, the
answer goes back as one patch, and a record that rests `finished` shows its fields
([`weaves.md`](weaves.md)).

The requirements are `WALK-*` in [`specs/12-walk-through.md`](../../specs/12-walk-through.md).

## What the seam owns

- the weave, its cases, the leaf that runs the command, the threading, and the script that runs
  it on this device
- a job as data: the `for` line, the `wanted` list, and the `confirm` of a job that is hard to undo,
  and the two kept jobs, "add a weave Thread Flow runs" and "add a folder Thread Flow works in"
- the five forms and their check
- the places code can look, the search there, and its bounds
- the words a person is asked with, the first time and after each miss
- the three prompts, the settings, and the call of the model
- the fields of the record the command reads and writes

It does not own what is done with the facts. Nothing applies them: a record that rests `finished`
with `complete` `true` holds them, and the next item is the code that reads such a record and calls
the `Settings` operation the job names. It does not own the card's side, which knows no weave by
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
| the command | this device's file system | the names under the places the model says the person meant, three folders deep, read and never opened |
| the command | the model's host | a prompt; then either the job's facts, each with its description, example, choices, and the value taken for it, or the jobs with their facts; the places' names, and what was found at one; and what the person typed; under 16,000 bytes; no reasoning, one JSON object, and at most 300 output tokens asked for |
| the model's host | the command | one JSON object, read as data and checked |

The command trusts the model to understand and for nothing else. A value is kept only when
code finds it has the form: a job that is listed, a choice that is listed, a path that is on
this device. What the person types costs one call, and a second only to pick among what code found
where they said a path is, or to choose another job.

## The pattern each piece follows

| piece | pattern | ids |
|---|---|---|
| the command over the inference port | Ports and adapters | `WALK-model`, `WALK-key` |
| the model reads every fact in one reply | Slot filling | `WALK-reads-every`, `WALK-takes-all`, `WALK-corrects` |
| the model picks, code lists and checks | Constrained choice: pick among what exists | `WALK-choose`, `WALK-places`, `WALK-candidates` |
| the words after a miss | Progressive reprompt, bounded | `WALK-reprompt`, `WALK-misses` |
| the value in the next question, or an outright one | Confirmation by cost of error | `WALK-questions`, `WALK-confirm` |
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

**Why the model says the place, and a second call picks.** Code once looked for `desktop` in the
answer, which is code reading what a person typed, and in English only. Three ways were weighed.
Code could list every place before the first call: one call always, but then every answer about a
path sends the names in a person's desktop, documents, and downloads to the model's host, asked or
not, and 20 candidates seldom hold the one meant. The model could give the place and a word to
match, and code match it: one call, but then code and not the model decides what "the small one"
is. So the model gives the place, code lists what is there, and the same prompt reads the same
words again with the list. That is a second call only for a path told by where it is. The place is
kept, so the answers after it see the list at once and need one.

**Why the statement is read for the facts in the call that chooses the job.** The jobs' facts are
short beside a second call, and their size is capped when the folder is read. Were the job chosen
first, every statement would cost two.

**Why the values taken are sent.** "No, the other one" is a correction only to a reader who knows
which one was taken. The policy has only what the job needs sent, and this job needs them: the
values of this walk's own facts, and nothing else of the record.

**Why a correction that cannot be used drops the old value.** The person said the old one is
wrong. Keeping it would complete the record with a value they had taken back.

**Why choosing a job adds no state, and stopping does.** A record with no job chosen is not
complete, so it rests `returned` with a question, as a record with a fact missing does. A walk the
person stopped has nothing to ask, did not fail, and belongs to nobody else. Of `stol`'s four kinds
`finished` is the nearest; a state of its own lets its `why` say the rest, and `complete` stays
`false`, which is what whoever applies the facts must read.

**Why a missed walk ends by itself.** After the third miss the person is shown what exists and
offered the way out. If the next words give nothing either, another asking would be the fourth the
policy forbids, so the walk stops and says so.

**Why a costly job holds its question, and not a mark.** The words that ask before something is
deleted or sent must name what is deleted or sent. A job that only said it was costly would get a
sentence code made up. Its `confirm` is the sentence, checked to show every fact.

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

- The command has never called a real model. The three prompts, the 300 output tokens, `effort`
  `none`, the JSON mode, and the model the settings name are unproved together. OpenRouter's
  documents say `effort` `none` turns reasoning off and that the model takes `reasoning` and
  `response_format`; whether this model obeys, and whether it rejects `none`, is not shown.
- Whether a small model picks the right job, place, and candidate, gives `Tiny` for "call it
  Tiny", leaves a fact not stated null, and tells a correction, a stop, or a yes from an answer, is
  not shown. The reading prompt asks more of one reply than it did when it read one fact.
- The cost of a walk-through is worked out from the prompts' sizes and the price, not measured.
- Nothing applies the facts a record gathers.
- Nothing tells the command the folders Thread Flow works in: the variable is read, and nothing
  sets it.
- A weave Thread Flow starts gets the hub's environment. Whether the key and the home folder
  reach the command that way on a person's device is not shown.
