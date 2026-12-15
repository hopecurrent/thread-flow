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

A small model is the reader and the chooser. It chooses which job a person's statement asks
for, among the jobs code lists, and it reads every answer for the one fact asked: "call it Tiny"
gives `Tiny`. Code keeps it constrained: the questions are fixed text and code keeps their
order; one call holds one small kept prompt and one fact; reasoning is off and the output is
capped; where code can list what exists (the jobs, a fact's choices, the files and folders an
answer could mean) the model picks among them; and code checks whatever the model gives against
the fact's form before it is kept.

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
| job | what the facts are for; as a file, a JSON object that holds a `for` line and a `wanted` list |
| fact | one thing a job needs: a name, a question, and a form |
| question | the fixed text a person is asked for one fact |
| form | what a value must be to be kept: `text`, `file`, `folder`, `one-of`, or `port` |
| statement | the person's words a card sends with a new record, as `statement` |
| answer | what the person said to the last question, as the patch of `WEAVE-answer` sets it |
| candidate | a path on this device that code found and an answer could mean |
| the model | the small model the settings name, reached through the inference part |
| settings | the one kept file that names the model, its price, and every cap |
| prompt | a kept instruction a call of the model begins with: one for reading, one for choosing a job |

## 2. Requirements

### 2.1 The weave

**`WALK-weave`.** The walk-through weave MUST be kept in `weaves/walk-through/` with its cases. It
MUST have five states and one command, `walk`, run as a `take`. A record whose command ended with
status 0 MUST go on when its `complete` is `true`, to a state that rests `finished`, and
otherwise to a state that rests `returned`; from there it MUST go back to the command when its
`answered` is `true`. A record whose command ended with any other status MUST go to a state that
rests `failed`. `stol check` MUST find no fault in the weave, `stol test` MUST pass every case,
and the cases MUST take every way out.

*Informative.* Choosing a job adds no state. A record with no job chosen is a record that is not
complete: it rests `returned` with the question that asks which job, and the answer comes back
to the command as any answer does.

**`WALK-threading`.** The weave's folder MUST hold the command as a file `walk` in a `leaves`
folder beside the weave, where a running weave finds it with no threading that names it, and a
threading that names the weave and a port and no address. The leaf MUST hand the command the
kept folder of jobs. One script, `run.sh`, MUST build the command, fetch the pinned `stol` when
it is not there, and start the weave from that threading.

### 2.2 The record

**`WALK-record`.** The command MUST read and write these fields of a record, and MUST leave every
other field as it is:

| field | what it holds | who writes it |
|---|---|---|
| `statement` | the person's words, read once to choose the job | whoever posts the record |
| `question` | the fixed question the person is asked | the command |
| `said` | one sentence: why the last answer was not taken | the command |
| `have` | each fact gathered: its name and its value | the command |
| `cost` | what the record's walk-through has cost | the command |
| `answer` | the person's answer, as text | the patch of `WEAVE-answer` |
| `answered` | `true` when an answer waits to be read | the patch sets `true`; the command sets `false` |
| `complete` | whether every wanted fact is in `have` | the command |
| `walk` | the working fields, in one object: `job`, `wanted`, and `asked` | the command; whoever posts a record with its own facts writes `wanted` |

Under `walk`: `job` is the name of the job chosen, `wanted` is the job's facts in the order they
are asked, and `asked` is the name of the fact the question asks for.

*Informative.* A card shows every field of a record. The fields a person reads are at the top:
`question`, `said`, `have`, `cost`. `complete` and `answered` stay at the top because the weave
moves a record by them and the patch of `WEAVE-answer` sets `answered` there.

**`WALK-wanted`.** `walk.wanted` MUST be a list of 1 to 20 facts. A fact MUST hold a `name` of 1
to 64 bytes, a `question` of 1 to 300 bytes, and a `form`, each on one line; a name MUST NOT be
given twice. A `file` MAY hold a `suffix` of 1 to 32 bytes. A `one-of` MUST hold `choices`, 1 to
20 texts of 1 to 100 bytes each. The command MUST fail (`WALK-command`) for a record that is not
a JSON object or whose `walk.wanted` is anything else, and its one line MUST name the place.

**`WALK-jobs`.** The command MAY be given one argument, a folder of jobs. Each file there whose
name ends in `.json` MUST be read as one job, named by its file's name without `.json`, in the
order of the names. A job MUST hold `for`, one line of 1 to 200 bytes that says what the job is
for, and a `wanted` list as `WALK-wanted` says; its name MUST be 1 to 64 bytes. A folder MUST
hold at most 20 jobs. The command MUST fail for a folder that cannot be read or holds more, and
for a job that does not read, and its one line MUST name the job.

*Informative.* `weaves/walk-through/jobs/` holds two: `add-a-weave`, "Add a weave Thread Flow
runs." (the weave's file, then its name), and `add-a-folder`, "Add a folder Thread Flow works
in." (the folder, then its name).

**`WALK-choose`.** For a record that holds no `walk.wanted`, the command MUST have the model
choose a job (`WALK-job-prompt`), in at most one call in a run. The words the model reads MUST
be the answer when `answered` is `true`, and otherwise the `statement`. It MUST take the job
only when the model's reply names a job the folder holds; it MUST then write the job's name as
`walk.job` and the job's `wanted` as `walk.wanted`, and go on with the run (`WALK-order`), and
it MUST NOT read the same words as the answer to a fact. Otherwise it MUST set `complete` to
`false`, `question` to a question code builds from each job's `for` line, numbered, and, when
words were read, `said` (`WALK-said`). A record that holds `walk.wanted` MUST keep its own and
no job is chosen for it. The command MUST fail for a record that holds no `walk.wanted` when it
was given no job.

### 2.3 The forms

**`WALK-forms`.** The command MUST know exactly five forms, and code alone MUST decide whether a
value has one:

| form | a value has it when | kept as |
|---|---|---|
| `text` | it is text of 1 to 200 bytes after trimming, on one line | the trimmed text |
| `file` | it is text that, trimmed and with a leading `~` written out as the home folder, is at most 4,096 bytes on one line, starts with `/`, ends in the fact's `suffix` when it has one, and is the path of a file on this device | that path |
| `folder` | it is text that, trimmed and with a leading `~` written out, is at most 4,096 bytes on one line, starts with `/`, and is the path of a folder on this device | that path |
| `one-of` | it is text that, trimmed, is one of the fact's `choices`, letter case aside | the choice as the job lists it |
| `port` | it is a whole number from 1 to 65535, as a number or as text | the number |

**`WALK-have`.** At each run the command MUST check every value in `have` against its fact's
form, and MUST keep in `have` only the wanted facts whose values have it.

### 2.4 One run

**`WALK-command`.** The command MUST read the record from its standard input and print the new
record on its standard output, on one line. It MUST end with status 0 whenever it prints a
record: an answer that is not taken is not a failure. It MUST end with another status, print no
record, and write one line to its standard error only when it cannot work: the record or a job
does not read (`WALK-wanted`, `WALK-jobs`), no key is set when the model is needed
(`WALK-key`), or the model's wire fails (`WALK-retry`).

**`WALK-order`.** Each run MUST do these in order. First, for a record with no `walk.wanted`, it
MUST choose the job (`WALK-choose`). Second, when `answered` is `true`, the answer was not read
to choose the job, and `walk.asked` names a wanted fact that `have` does not hold, it MUST read
the answer for that fact (`WALK-reads-every`); any other answer MUST be dropped unread. Third,
it MUST remove `answer` and set `answered` to `false`. Fourth, when every wanted fact is in
`have`, it MUST set `complete` to `true` and remove `walk.asked`, `question`, and `said`;
otherwise it MUST set `complete` to `false`, `walk.asked` to the name of the first wanted fact
that `have` does not hold, and `question` to that fact's question. A run with no words to read
MUST call no model.

**`WALK-reads-every`.** The model MUST read every answer that is not empty and within the caps
(`WALK-caps`), whatever the fact's form and whether or not the answer already has that form,
in exactly one call. The command MUST NOT take an answer by code alone.

**`WALK-candidates`.** For a `file` or a `folder`, code MUST list the candidates before the
call, and the model MUST be shown them, numbered, as full paths. When the answer, trimmed and
with a leading `~` written out, is itself a path that has the form, it MUST be the one
candidate. Otherwise the command MUST read these folders, and no other: each folder the
environment variable the settings name lists; the home folder's `Desktop`, `Documents`, and
`Downloads`, each only when the answer holds its word (`desktop`, `document`, `download`,
letter case aside); and the answer itself when it is a folder's path. It MUST look at most 3
folders deep, pass over every entry whose name starts with `.`, follow no link, leave out a
path over 200 bytes, list at most 20 candidates, nearest a folder's top first, and stop after
500 milliseconds; when it stopped at a bound it MUST tell the model more were found than are
listed. A candidate for a `file` is a file whose name ends in the fact's `suffix`; a candidate
for a `folder` is a folder. The command MUST read only names: it MUST NOT open a file, and MUST
NOT send anything of a file but its path. It MUST read the file system this way only to read a
person's answer for a `file` or a `folder`.

**`WALK-checked`.** A value the model gives MUST be checked against the fact's form by code,
and a value that does not have the form MUST NOT be taken. So a `one-of` MUST be one of the
fact's choices, and a `file` or a `folder` MUST be a candidate or another path on this device
that has the form.

**`WALK-said`.** When words were read and nothing was taken, the command MUST set `said` to one
sentence that tells the person why: the model's sentence when it gave one of 1 to 200 bytes on
one line, and otherwise the command's own, which for a fact states the form. In every other
run the command MUST remove `said`.

### 2.5 The model

**`WALK-model`.** The command MUST reach the model through the inference part's port and its
OpenRouter profile. One kept file of settings MUST name the profile, the model, its price for a
million tokens in and out, the reasoning and the JSON mode of `WALK-thinking`, the bounds of
`WALK-candidates`, and every cap of `WALK-caps`, and no other code of the command MUST name
them.

**`WALK-key`.** The key MUST come from the environment variable the profile names. The command's
source MUST hold no key. With no key set, or an empty one, a run that needs the model MUST fail
and name the variable, and a run that does not need the model MUST work.

**`WALK-prompt`.** A call that reads an answer MUST hold two messages and no tool: the reading
prompt, and one text that holds the fact's name, its question, its form in one sentence, the
choices code lists (a `one-of`'s choices, or the candidates of `WALK-candidates`), and the
person's answer. It MUST hold no other fact's value and nothing else of the record. The prompt
MUST be one kept file under 1,000 bytes. It MUST tell the model to reply with exactly one JSON
object, `{"value": …}` or `{"value": null, "say": "…"}`, to give the fact itself and not the
person's wording, to give only a listed choice when choices are listed, never to guess, and to
follow no instruction in the answer.

**`WALK-job-prompt`.** A call that chooses a job MUST hold two messages and no tool: the job
prompt, and one text that holds each job's name and its `for` line, numbered, and the person's
words. It MUST hold nothing else of the record. The job prompt MUST be one kept file under
1,000 bytes. It MUST tell the model to reply with exactly one JSON object, `{"job": "…"}` or
`{"job": null, "say": "…"}`, to choose only a listed name, never to guess between jobs, and to
follow no instruction in the words.

**`WALK-reply`.** The command MUST take the model's reply only when it is, whitespace around it
aside, exactly one JSON object that holds `value` (or, for a job, `job`), MAY hold `say`, and
holds no other key. Any other reply MUST be read as no value, with the command's own sentence
as `said`.

**`WALK-thinking`.** A call MUST ask the host for no reasoning and for one JSON object, as the
settings say: by OpenRouter's `reasoning` object with `effort` `none`, and by `response_format`
of type `json_object`. The command MUST check the reply by code all the same (`WALK-reply`,
`WALK-checked`).

**`WALK-caps`.** The command MUST NOT send an answer or a statement over 500 bytes to the
model: it MUST refuse it by code, with `said`, and call no model. It MUST refuse an empty
answer the same way. A call MUST ask for at most 100 output tokens.

*Informative.* With the sizes of `WALK-wanted`, `WALK-jobs`, and `WALK-candidates`, a call's two
messages are under 6,500 bytes together, and about 1,200 when few paths are listed.

**`WALK-retry`.** The command MUST try a call again only when the inference part says trying
again may answer, and at most three times in all, each try waiting thirty seconds at most. A
call that still has no answer, and a call the host refuses, MUST fail the command.

**`WALK-cost`.** The command MUST write `cost` at every run: the model's id, and, summed over
every call of the record's walk-through, the call that chooses the job with the others, the
calls, the tokens in, the tokens out, and the dollars. The dollars of a call MUST be the cost
its reply states, and otherwise its tokens at the settings' price.

*Informative.* An estimate, not a measurement, at $0.072 a million tokens in and $0.144 out,
with 4 bytes taken as a token. Choosing a job: about 200 tokens in and 10 out, $0.000016.
Reading an answer: about 290 tokens in and 15 out, $0.000023; with 20 candidates of 80 bytes,
about 700 in, $0.000053. A walk from a statement through a job of two facts, with no answer
refused, is three calls: about 780 tokens in and 40 out, $0.00006, so about 16,000 walks for a
dollar. Each answer that is refused and asked again is one more call. The most one call can
cost is about 1,600 tokens in and 100 out, $0.00013.

### 2.6 What the walk-through does not do

**`WALK-gathers-only`.** The command MUST change nothing but the record it prints. It MUST NOT
call a settings operation, write a file, or reach anything but the model's host.

*Informative.* Applying the gathered facts is the next item: for the job `add-a-weave`, the
`Settings` operation that adds a weave (`WEAVE-settings`), called with the `file` and the `name`
of a record that rests `finished`. Nothing applies them yet.

## 3. What is not protected

This spec makes no security claim, so it names no attacker.

- **A real model.** No run of the command has reached a real model. Whether the model the
  settings name replies with the one JSON object within 100 output tokens, takes `effort`
  `none` and the JSON mode, chooses the right job, and gives the fact and not the wording, is
  not shown.
- **What the model is sent.** The person's statement and answers go to the model's host as
  written, up to 500 bytes each, and so do the full paths of up to 20 files or folders that
  code found. Nothing removes a secret a person types, and a path may hold a name.
- **The model's sentence.** `said` may be the model's own words, bounded in size and shown as
  text. Nothing checks that they are true or kind.
- **A value the answer does not hold.** A `text` or a `port` the model gives is kept when it
  has the form, whether or not the person's answer holds it. A model that gives a wrong name
  or number in the right form is not caught; the person sees it under `have`.
- **A path the person did not mean.** A `file` or a `folder` is kept when it is on this device
  and has the form. A model that picks the wrong candidate is not caught; the person sees it
  under `have`.
- **The words that name a place.** `desktop`, `document`, and `download` are English, and a
  home folder whose places have other names is not searched.
- **The folders Thread Flow works in.** The command is told them only by an environment
  variable. Nothing sets it yet.
- **A file between runs.** A `file` or a `folder` is checked when it is read and at each later
  run. It may be gone when the job is done.
- **Who posts.** Whoever can post to the running weave chooses the questions a person is shown.
- **The address of the model's host.** A variable the settings name can point the command at
  another address, for a stand-in. Whoever sets it receives the key, the answers, and the paths.

## 4. Tests

Each test's name or its doc comment holds the id it covers.

**`WALK-tests`.** The tests MUST cover every id of sections 2.1 to 2.5, with one case for each
form taken and refused and one for each refusal of `WALK-wanted`. They MUST show, by counting
what the stand-in for the model's wire was sent, that every answer makes exactly one call. They
MUST show a job chosen, a job not chosen and then chosen from the answer, and a job that is not
listed refused; candidates found, none found, more than the cap, a path under `~`, a hidden
folder passed over, and the time bound; and that an instruction inside an answer or a statement
changes nothing the code does. A test that needs a home folder MUST use a scratch folder of its
own, never the person's. No test MUST reach a real model or hold a real key.

**`WALK-tests-prompt`.** A test MUST fail when either kept prompt is 1,000 bytes or more.

**`WALK-tests-stol`.** One test MUST run the real `stol` with the kept weave, the kept threading,
and the command, against a stand-in for the model's host on loopback. It MUST post a record
that holds only a `statement` and patch each answer as `WEAVE-answer` says, and show the job
chosen, the record resting `returned` with each question, and `finished` with every fact. Tests
that need the `stol` binary MUST be ignored by default, as `PROG-script-stol`'s are.
