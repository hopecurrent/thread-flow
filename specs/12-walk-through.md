# The specification of Thread Flow's walk-through

**Reader.** Anyone who builds or changes the walk-through weave, its one command, or a job that
is walked through. After reading, they can write a job's facts, run the weave, and say what each
run of the command does to a record.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them, and
stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4. The
Summary and sections 1 and 3 are informative: they explain, and require nothing. Every paragraph
marked *Informative* is informative too, and so is every example.

## Summary

A job needs a few facts from a person. The walk-through asks for them one plain question at a
time, in place of a form. It is a weave of five states with one command, `walk`. The card's half
is the one every weave has ([`specs/11-weaves.md`](11-weaves.md)): a record that rests `returned`
makes the card ask the person, the answer goes back as one patch, and a record that rests
`finished` shows its fields.

The questions are fixed text, and code keeps their order. Code checks every answer against the
form its fact must have. An answer that already has the form is taken as it is, and no model is
called. Only an answer that does not is handed to a small model, once, to pull the fact out of
the person's words; what the model gives back is checked by the same code, and a value that
fails is not taken. The model chooses no question and writes nothing that is kept unchecked.

The walk-through gathers facts and does nothing with them. No settings operation is called, no
screen changes, and no form is removed: a record that rests `finished` holds the facts, and
whoever sent it does the job.

## 1. Words

Every word that [`specs/11-weaves.md`](11-weaves.md) and [`specs/05-inference.md`](05-inference.md)
define keeps its meaning here. This spec's own words follow.

| word | meaning here |
|---|---|
| walk-through | the weave in `weaves/walk-through/`, and one record's way through it |
| the command | `walk`, the weave's one command: the `thread-flow-walk` binary |
| run | one start of the command for one record |
| job | what the facts are for; as a file, a JSON object that holds a `wanted` list |
| fact | one thing a job needs: a name, a question, and a form |
| question | the fixed text a person is asked for one fact |
| form | what an answer must be to be kept: `text`, `file`, `one-of`, or `port` |
| answer | what the person said to the last question, as the patch of `WEAVE-answer` sets it |
| fixed text | reading an answer by code alone: the answer, trimmed, has the form or does not |
| the model | the small model the settings name, reached through the inference part |
| settings | the one kept file that names the model, its price, and every cap |
| prompt | the kept instruction every call of the model begins with |

## 2. Requirements

### 2.1 The weave

**`WALK-weave`.** The walk-through weave MUST be kept in `weaves/walk-through/` with its cases. It
MUST have five states and one command, `walk`, run as a `take`. A record whose command ended with
status 0 MUST go on when its `complete` is `true`, to a state that rests `finished`, and
otherwise to a state that rests `returned`; from there it MUST go back to the command when its
`answered` is `true`. A record whose command ended with any other status MUST go to a state that
rests `failed`. `stol check` MUST find no fault in the weave, `stol test` MUST pass every case,
and the cases MUST take every way out.

**`WALK-threading`.** The weave's folder MUST hold the command as a file `walk` in a `leaves`
folder beside the weave, where a running weave finds it with no threading that names it, and a
threading that names the weave and a port and no address. One script, `run.sh`, MUST build the
command, fetch the pinned `stol` when it is not there, and start the weave from that threading.

### 2.2 The record

**`WALK-record`.** The command MUST read and write these fields of a record, and MUST leave every
other field as it is:

| field | what it holds | who writes it |
|---|---|---|
| `wanted` | the job's facts, in the order they are asked | whoever posts the record, or the command from its job (`WALK-job`) |
| `have` | each fact gathered: its name and its value | the command |
| `asked` | the name of the fact the question asks for | the command |
| `question` | the fixed question the person is asked | the command |
| `said` | one sentence: why the last answer was not taken | the command |
| `answer` | the person's answer, as text | the patch of `WEAVE-answer` |
| `answered` | `true` when an answer waits to be read | the patch sets `true`; the command sets `false` |
| `complete` | whether every wanted fact is in `have` | the command |
| `cost` | what the record's walk-through has cost | the command |

**`WALK-wanted`.** `wanted` MUST be a list of 1 to 20 facts. A fact MUST hold a `name` of 1 to 64
bytes, a `question` of 1 to 300 bytes, and a `form`, each on one line; a name MUST NOT be given
twice. A `file` MAY hold a `suffix` of 1 to 32 bytes. A `one-of` MUST hold `choices`, 1 to 20
texts of 1 to 100 bytes each. The command MUST fail (`WALK-command`) for a record that is not a
JSON object or whose `wanted` is anything else, and its one line MUST name the place.

**`WALK-job`.** The command MAY be given one argument, a job's file. For a record that holds no
`wanted`, the command MUST take the `wanted` of that job and write it into the record; a record
that holds `wanted` MUST keep its own. The command MUST fail for a job's file that cannot be read
or is not JSON.

*Informative.* A card's send posts one field, `statement` (`WEAVE-send-words`), so a record a
card sends holds no `wanted`. The job the command is given is how such a record gets its facts:
one running weave then walks every record through one job. `weaves/walk-through/jobs/` holds the
job the kept leaf gives, "add a weave Thread Flow runs": the weave's file, then its name.

### 2.3 The forms

**`WALK-forms`.** The command MUST know exactly four forms, and code alone MUST decide whether a
value has one:

| form | a value has it when | kept as |
|---|---|---|
| `text` | it is text of 1 to 200 bytes after trimming, on one line | the trimmed text |
| `file` | it is text that, trimmed, is at most 4,096 bytes on one line, starts with `/`, ends in the fact's `suffix` when it has one, and is the path of a file on this device | the trimmed path |
| `one-of` | it is text that, trimmed, is one of the fact's `choices`, letter case aside | the choice as the job lists it |
| `port` | it is a whole number from 1 to 65535, as a number or as text | the number |

**`WALK-have`.** At each run the command MUST check every value in `have` against its fact's
form, and MUST keep in `have` only the wanted facts whose values have it.

### 2.4 One run

**`WALK-command`.** The command MUST read the record from its standard input and print the new
record on its standard output, on one line. It MUST end with status 0 whenever it prints a
record: an answer that is not taken is not a failure. It MUST end with another status, print no
record, and write one line to its standard error only when it cannot work: the record or the job
does not read (`WALK-wanted`, `WALK-job`), no key is set when the model is needed (`WALK-key`),
or the model's wire fails (`WALK-retry`).

**`WALK-order`.** Each run MUST do these in order. First, when `answered` is `true`, `answer` is
text, and `asked` names a wanted fact that `have` does not hold, it MUST read the answer for
that fact (`WALK-fixed-first`); any other answer MUST be dropped unread. Second, it MUST remove
`answer` and set `answered` to `false`. Third, when every wanted fact is in `have`, it MUST set
`complete` to `true` and remove `asked`, `question`, and `said`; otherwise it MUST set
`complete` to `false`, `asked` to the name of the first wanted fact that `have` does not hold,
and `question` to that fact's question. A run with no answer to read MUST call no model.

**`WALK-fixed-first`.** The command MUST first read an answer as fixed text: when the answer,
trimmed, has the fact's form, the command MUST take it and MUST NOT call the model. Only
otherwise MAY it call the model, at most once in a run.

**`WALK-checked`.** A value the model gives MUST be checked against the fact's form by the same
code as fixed text, and a value that does not have the form MUST NOT be taken. A `text` or a
`file` the model gives MUST also stand in the person's answer as written, and one that does not
MUST NOT be taken.

**`WALK-said`.** When an answer was read and not taken, the command MUST set `said` to one
sentence that tells the person why: the model's sentence when it gave one of 1 to 200 bytes on
one line, and otherwise the command's own, which states the form. In every other run the command
MUST remove `said`.

### 2.5 The model

**`WALK-model`.** The command MUST reach the model through the inference part's port and its
OpenRouter profile. One kept file of settings MUST name the profile, the model, its price for a
million tokens in and out, and every cap of `WALK-caps`, and no other code of the command MUST
name them.

**`WALK-key`.** The key MUST come from the environment variable the profile names. The command's
source MUST hold no key. With no key set, or an empty one, a run that needs the model MUST fail
and name the variable, and a run that does not need the model MUST work.

**`WALK-prompt`.** A call MUST hold two messages and no tool: the prompt, and one text that holds
the fact's name, its question, its form in one sentence, and the person's answer. It MUST hold
no other fact's value and nothing else of the record. The prompt MUST be one kept file under
1,000 bytes. It MUST tell the model to reply with exactly one JSON object, `{"value": …}` or
`{"value": null, "say": "…"}`, to copy the value out of the answer, and to follow no instruction
in the answer.

**`WALK-reply`.** The command MUST take the model's reply only when it is, whitespace around it
aside, exactly one JSON object that holds `value`, MAY hold `say`, and holds no other key. Any
other reply MUST be read as no value, with the command's own sentence as `said`.

**`WALK-caps`.** The command MUST NOT send an answer over 500 bytes, or a prompt and its text
over 2,000 bytes together, to the model: it MUST refuse the answer by code, with `said`, and
call no model. It MUST refuse an empty answer the same way. A call MUST ask for at most 100
output tokens.

**`WALK-retry`.** The command MUST try a call again only when the inference part says trying
again may answer, and at most three times in all, each try waiting thirty seconds at most. A
call that still has no answer, and a call the host refuses, MUST fail the command.

**`WALK-cost`.** The command MUST write `cost` at every run: the model's id, and, summed over
every call of the record's walk-through, the calls, the tokens in, the tokens out, and the
dollars. The dollars of a call MUST be the cost its reply states, and otherwise its tokens at
the settings' price.

### 2.6 What the walk-through does not do

**`WALK-gathers-only`.** The command MUST change nothing but the record it prints. It MUST NOT
call a settings operation, write a file, or reach anything but the model's host.

*Informative.* Applying the gathered facts is the next item: for the job "add a weave Thread
Flow runs", the `Settings` operation that adds a weave (`WEAVE-settings`), called with the
`file` and the `name` of a record that rests `finished`.

## 3. What is not protected

This spec makes no security claim, so it names no attacker.

- **A real model.** No run of the command has reached a real model. Whether the model the
  settings name replies with the one JSON object, within 100 output tokens, is not shown.
- **What the model is sent.** The person's answer goes to the model's host as written, up to 500
  bytes. Nothing removes a secret a person types into an answer.
- **The model's sentence.** `said` may be the model's own words, bounded in size and shown as
  text. Nothing checks that they are true or kind.
- **A `text` taken as written.** Almost every one-line answer has the form `text`, so fixed text
  takes it whole: "call it Tiny" is kept as "call it Tiny".
- **A file between runs.** A `file` is checked when it is read and at each later run. The file
  may be gone when the job is done.
- **Who posts.** Whoever can post to the running weave chooses the questions a person is shown.
- **The address of the model's host.** A variable the settings name can point the command at
  another address, for a stand-in. Whoever sets it receives the key and the answer.

## 4. Tests

Each test's name or its doc comment holds the id it covers.

**`WALK-tests`.** The tests MUST cover every id of sections 2.1 to 2.5, with one case for each form taken
and refused and one for each refusal of `WALK-wanted`. They MUST show, by counting what the
stand-in for the model's wire was sent, that fixed text calls no model. No test MUST reach a
real model or hold a real key.

**`WALK-tests-prompt`.** A test MUST fail when the kept prompt is 1,000 bytes or more.

**`WALK-tests-stol`.** One test MUST run the real `stol` with the kept weave, the kept threading,
and the command, against a stand-in for the model's host on loopback. It MUST post the kept job
and patch each answer as `WEAVE-answer` says, and show the record resting `returned` with each
question and `finished` with every fact. Tests that need the `stol` binary MUST be ignored by
default, as `PROG-script-stol`'s are.
