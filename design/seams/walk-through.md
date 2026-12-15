# The walk-through seam

**Question.** How does Thread Flow get the few facts a job needs from a person without a form,
at next to no model cost, and without a model deciding what is asked or what is kept?

**Answer.** A weave asks, and code decides. The walk-through is a weave of five states in
`weaves/walk-through/`, with one command, `walk`, the `thread-flow-walk` binary of `crates/walk`.
A job's facts are data: each has a name, a fixed question, and a form. Each run of the command
reads the person's last answer for the one fact asked, by fixed text first, and writes the next
question. A small model is called only for an answer that fixed text does not take, to pull the
one fact out of the person's words, and what it gives back passes the same check. The card's
half is the weaves seam, unchanged: a record that rests `returned` asks the person, the answer
goes back as one patch, and a record that rests `finished` shows its fields
([`weaves.md`](weaves.md)).

The requirements are `WALK-*` in [`specs/12-walk-through.md`](../../specs/12-walk-through.md).

## What the seam owns

- the weave, its cases, the leaf that runs the command, the threading, and the script that runs
  it on this device
- a job as data: the `wanted` list, and the kept job "add a weave Thread Flow runs"
- the four forms and their check
- the prompt, the settings, and the one call of the model
- the fields of the record the command reads and writes

It does not own what is done with the facts. Nothing applies them: a record that rests
`finished` holds them, and the next item is the code that reads such a record and calls the
`Settings` operation the job names. It does not own the card's side, which knows no weave by
name (`WEAVE-no-names`).

## The sides

| side | what it knows |
|---|---|
| `weaves/walk-through` | the states, the ways out, the cases, the job, and where the command is |
| `walk` | a record's fields, the forms, the order of a run, the prompt, the settings, the cost |
| `inference` | the call, the turn, the OpenRouter profile, the wire, and why a call failed |
| `stol` | how a record moves; it runs the command and takes what it prints |
| the weaves seam | how a card asks the person and patches the answer |

## What crosses

| from | to | what |
|---|---|---|
| a running weave | the command | the record, on standard input |
| the command | a running weave | the new record, on standard output, and status 0; or one line and another status |
| the command | the model's host | the prompt, one fact's name, question, and form, and the person's answer, at most 2,000 bytes; at most 100 output tokens asked for |
| the model's host | the command | one JSON object, read as data and checked against the form |

The command trusts the model for nothing. A value is kept only when code finds it has the form,
and a `text` or a `file` only when it also stands in the person's answer as written.

## The pattern each piece follows

| piece | pattern | ids |
|---|---|---|
| the command over the inference port | Ports and adapters | `WALK-model`, `WALK-key` |
| fixed text before the model | Guard clause; the cheapest check first | `WALK-fixed-first` |
| the form check on every value | Validation at the boundary | `WALK-forms`, `WALK-checked`, `WALK-have` |
| the recording in place of the wire | Fake | `WALK-tests` |
| the caps | Bounded sizes | `WALK-wanted`, `WALK-caps` |
| three tries | Bounded retry | `WALK-retry` |

**Why its own transport.** The server's transport over HTTP belongs to the hub: it tells the
network log of each request and reads which run it serves. The command runs once for each
answer, outside the hub, so it holds the least one: one client, one longest wait, no redirect.
The call, the profile, the wire's shape, the usage, and the failure's kind are the inference
part's, reused whole.

**Why three tries with no wait between.** Thread Flow has no retry for a model call to follow:
a character's run fails on the first failed call. The command tries a call three times when the
inference part says trying again may answer, and waits for nothing between, since a person is
waiting for the next question.

## What nobody has verified

- The command has never called a real model. The prompt, the 100 output tokens, and the model
  the settings name are unproved together; a model that reasons before it answers may spend the
  tokens before it writes the object.
- The cost of a walk-through is worked out from the prompt's size and the measured price, not
  measured.
- A weave Thread Flow starts gets the hub's environment. Whether the key reaches the command
  that way on a person's device is not shown.
