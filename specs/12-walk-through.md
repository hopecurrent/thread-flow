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
time, in place of a form. It is a weave of six states with one command, `walk`. The card's half
is the one every weave has ([`specs/11-weaves.md`](11-weaves.md)): a record that rests `returned`
makes the card ask the person, the answer goes back as one patch, and a record that rests
`finished` shows its fields.

It is the first use of [`design/policies/models.md`](../design/policies/models.md): reading is
slot filling, asking is elicitation, and where this spec and that policy disagree the policy
wins. A small model reads every thing the person types, for every fact of the job: "call it
Tiny" gives `Tiny`, "~/work/tiny.stol.json and call it Tiny" gives a file and a name, "no, the
other one" replaces the file, and the first statement chooses the job and may give its facts
too. The model may say a fact is not stated, that the person wants to change an earlier answer,
leave one out, or stop.

Code keeps it constrained: the questions are text code builds from the job, and code keeps their
order; one call holds one small kept prompt and one job's facts; reasoning is off and the output
is capped; where code can list what exists (the jobs, a fact's choices, the places to look, the
files and folders there) the model picks among them; and code checks whatever the model gives
before it is kept. After a miss the person is asked in other words, with what exists and how to
give it, and a fixed number of times.

The walk-through gathers facts and does nothing with them. No settings operation is called, no
screen changes, and no form is removed: a record that rests `finished` with `complete` `true`
holds the facts, and whoever sent it does the job.

## 1. Words

Every word that [`specs/11-weaves.md`](11-weaves.md) and [`specs/05-inference.md`](05-inference.md)
define keeps its meaning here. This spec's own words follow.

| word | meaning here |
|---|---|
| walk-through | the weave in `weaves/walk-through/`, and one record's way through it |
| the command | `walk`, the weave's one command: the `thread-flow-walk` binary |
| run | one start of the command for one record |
| job | what the facts are for; as a file, a JSON object that holds a `for` line, a `wanted` list, and a `confirm` when it is hard to undo |
| fact | one thing a job needs, the policy's slot: a name, a question, a description, an example, and a form |
| question | the job's text a person is asked for one fact, with earlier values in it |
| reprompt | the words code asks with after a miss |
| miss | something the person typed that did not give what they were asked for, nor anything else |
| form | what a value must be to be kept: `text`, `file`, `folder`, `one-of`, or `port` |
| statement | the person's words a card sends with a new record, as `statement` |
| answer | what the person said to the last question, as the patch of `WEAVE-answer` sets it |
| place | where code can look: the home's desktop, documents, and downloads, a folder Thread Flow works in, or `anywhere`, all of those at once; or a folder the person names by its path |
| candidate | a path on this device that code found at a place the person said |
| taken | kept in `have`: the model gave it, and code found it has the form |
| the model | the small model the settings name, reached through the inference part |
| settings | the one kept file that names the model, its price, and every cap |
| prompt | a kept instruction a call of the model begins with: one for reading, one for choosing a job, one for reading the answer to an outright question |

## 2. Requirements

### 2.1 The weave

**`WALK-weave`.** The walk-through weave MUST be kept in `weaves/walk-through/` with its cases. It
MUST have six states and one command, `walk`, run as a `take`. A record whose command ended with
status 0 MUST go on when its `complete` is `true`, to a state that rests `finished`; when its
`stopped` is `true`, to a second state, `stopped`, that rests `finished`; and otherwise to a
state that rests `returned`, from where it MUST go back to the command when its `answered` is
`true`. A record whose command ended with any other status MUST go to a state that rests
`failed`. `stol check` MUST find no fault in the weave, `stol test` MUST pass every case, and the
cases MUST take every way out.

*Informative.* Choosing a job, a reprompt, and an outright question add no state: each is a
record that is not complete and rests `returned` with a question. A walk the person stopped is
another matter. `returned` would ask them again, `failed` would call their answer a fault, and
`forwarded` would say somebody else has it. Of `stol`'s four kinds `finished` is the nearest: the
person was asked and has answered. But it is not `gathered`, so it has its own state, whose `why`
the card shows, and the record says `stopped`, that it is not `complete`, and that nothing was
done. Whoever applies the facts of a record reads `complete`, and never the kind of rest alone.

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
| `statement` | the person's words, read once to choose the job and for its facts | whoever posts the record |
| `question` | the words the person is asked with | the command |
| `said` | one sentence: what was read and why it was not taken, or why the walk stopped | the command |
| `have` | each fact taken: its name and its value | the command |
| `cost` | what the record's walk-through has cost | the command |
| `answer` | the person's answer, as text | the patch of `WEAVE-answer` |
| `answered` | `true` when an answer waits to be read | the patch sets `true`; the command sets `false` |
| `complete` | whether every wanted fact is given, and confirmed when the job asks for that | the command |
| `stopped` | `true` when the walk ended before that; not there otherwise | the command |
| `walk` | the working fields, in one object | the command; whoever posts a record with its own facts writes `wanted`, and `confirm` when it needs one |

Under `walk`: `job` is the name of the job chosen; `wanted` is the job's facts in the order they
are asked; `confirm` is its outright question; `asked` is the name of the fact asked for, or
`confirming` is `true` when a yes is; `misses` counts the misses since that was first asked;
`looked` holds, by a fact's name, the place the person said it is; `skipped` lists the facts left
out; and `heard` is the last answer as it was typed, when it was a miss. A working field of
another shape MUST be read as none. A record that is complete or stopped MUST keep only `job`,
`wanted`, `confirm`, and `skipped` of them.

*Informative.* A card shows every field of a record. The fields a person reads are at the top:
`question`, `said`, `have`, `cost`. `complete`, `stopped`, and `answered` stay at the top because
the weave moves a record by them and the patch of `WEAVE-answer` sets `answered` there.

**`WALK-wanted`.** `walk.wanted` MUST be a list of 1 to 20 facts. A fact MUST hold a `name` of 1
to 64 bytes, a `question` of 1 to 300 bytes, a `description` of 1 to 200 bytes that says in one
sentence what the value is, an `example` of 1 to 100 bytes, and a `form`, each on one line; a name
MUST NOT be given twice. A fact MAY hold `optional`, `true` or `false`. A `question` MAY name a
fact in braces, which MUST be an earlier one that is not optional. A `file` MAY hold a `suffix` of
1 to 32 bytes. A `one-of` MUST hold `choices`, 1 to 20 texts of 1 to 100 bytes each. The facts as
the model is told them (`WALK-prompt`) MUST take at most 4,000 bytes. The command MUST fail
(`WALK-command`) for a record that is not a JSON object or whose `walk.wanted` is anything else,
and its one line MUST name the place.

**`WALK-secrets`.** The command MUST refuse, as a fact that does not read, a fact whose `name`,
`question`, or `description` holds one of these words, letter case aside: `key`, `keys`,
`apikey`, `password`, `passwords`, `passphrase`, `passcode`, `pin`, `token`, `tokens`, `secret`,
`secrets`, `credential`, `credentials`. Its line MUST point at the policy, Asking 7.

*Informative.* It is mechanical and crude on purpose: it guards whoever writes a job, not the
person. A fact that only sounds like a secret needs another word. A secret goes straight from the
person to where it is kept.

**`WALK-jobs`.** The command MAY be given one argument, a folder of jobs. Each file there whose
name ends in `.json` MUST be read as one job, named by its file's name without `.json`, in the
order of the names. A job MUST hold `for`, one line of 1 to 200 bytes that says what the job is
for, and a `wanted` list as `WALK-wanted` says, and MAY hold `confirm` (`WALK-confirm`); its name
MUST be 1 to 64 bytes. A folder MUST hold at most 20 jobs, which as the model is told them
(`WALK-job-prompt`) MUST take at most 8,000 bytes. The command MUST fail for a folder that cannot
be read or holds more, and for a job that does not read, and its one line MUST name the job.

*Informative.* `weaves/walk-through/jobs/` holds two: `add-a-weave`, "Add a weave Thread Flow
runs." (the weave's file, then its name), and `add-a-folder`, "Add a folder Thread Flow works
in." (the folder, then its name). Both are cheap to undo, so neither holds a `confirm`, and both
need every fact, so neither has an optional one.

**`WALK-choose`.** For a record that holds no `walk.wanted`, the command MUST have the model
choose a job (`WALK-job-prompt`). The words the model reads MUST be the answer when `answered` is
`true`, and otherwise the `statement`. It MUST take the job only when the model's reply names a
job the folder holds; it MUST then write the job's name as `walk.job`, its `wanted` as
`walk.wanted`, and its `confirm` when it has one, and take the facts the same reply gives
(`WALK-takes-all`). Otherwise it MUST ask which job the person means, with each job's `for` line,
numbered. A record that holds `walk.wanted` MUST keep its own and no job is chosen for it. The
command MUST fail for a record that holds no `walk.wanted` when it was given no job.

### 2.3 The forms

**`WALK-forms`.** The command MUST know exactly five forms, and code alone MUST decide whether a
value has one:

| form | a value has it when | kept as |
|---|---|---|
| `text` | it is text of 1 to 200 bytes after trimming, on one line | the trimmed text |
| `file` | the value is text that, trimmed and with a leading `~` written out as the home folder, is at most 4,096 bytes on one line, is an absolute path as this system writes one, ends in the fact's `suffix` when it has one, and is the path of a file on this device | that path |
| `folder` | the value is text that, trimmed and with a leading `~` written out, is at most 4,096 bytes on one line, is an absolute path as this system writes one, and is the path of a folder on this device | that path |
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

**`WALK-order`.** Each run MUST do these in order. First, it MUST read what the person typed, when
there is something to read: the statement or the answer for a record with no `walk.wanted`
(`WALK-choose`); otherwise the answer, when `answered` is `true` and a wanted fact that `have`
does not hold, or a yes, was asked for (`WALK-reads-every`). Any other answer MUST be dropped
unread. Second, it MUST remove `answer` and set `answered` to `false`. Third, it MUST write what
comes next: `stopped` `true` (`WALK-stop`, `WALK-misses`); or `complete` `true`, when every wanted
fact is in `have` or left out and the job needs no yes or has it (`WALK-confirm`); or a
`question`, for the first wanted fact that is neither. `question` and `said` MUST NOT stay from an
earlier run. A run with no words to read MUST call no model.

**`WALK-reads-every`.** The model MUST read every answer that is not empty and within the caps
(`WALK-caps`), whatever the fact's form and whether or not the answer already has that form. The
command MUST NOT take an answer by code alone, and MUST NOT look for a word in what the person
typed.

**`WALK-calls`.** A run MUST make one call for what the person typed, and MUST make a second only
to pick among candidates at a place the person just said (`WALK-candidates`), or to choose another
job from the same words (`WALK-corrects`). It MUST NOT make a third.

**`WALK-takes-all`.** Whatever was asked for, the command MUST take every fact the model's reply
gives a value for, each checked (`WALK-checked`), and MUST ask only for what is then missing.

**`WALK-corrects`.** A value for a fact that `have` holds MUST replace it. When the new value
cannot be taken, the old one MUST NOT be kept: the fact is missing and is asked for. A fact the
person wants to change without giving a new value MUST be let go and asked for. When the person
wants another job, and the record's job was chosen from the folder, the command MUST let the job
go and choose again from the same words; a fact of the new job whose value `have` already holds
MUST NOT be asked for again.

**`WALK-places`.** The model, and not code, MUST say where the person said a `file` or a `folder`
is, by one of the names code offers or by a folder's path. Code MUST offer `desktop`,
`documents`, and `downloads`, when the environment names the home folder; each folder the
environment variable the settings name lists, at most 20, by its own name; and `anywhere`, all of
those at once. A folder whose name is already offered MUST NOT be offered by name. A name code
does not know, and a path that is no folder on this device, MUST be refused with `said`. A
folder's path given as the value of a `file` MUST be read as a place.

**`WALK-candidates`.** For a `file` or a `folder` whose place the model gave, code MUST list the
candidates there and the model MUST pick among them in one more call that shows that fact, the
candidates, numbered, and the same words. What it picks there MUST be a candidate. With no
candidate there MUST be no such call. Later calls MUST show the candidates of a place said before
for as long as the fact's value is missing or is one of them, so that "the second one" and "no,
the other one" need one call. The command MUST look at most 3 folders deep, pass over every entry
whose name starts with `.`, follow no link, leave out a path over 200 bytes, list at most 20
candidates in one call, nearest a folder's top first, and stop after 500 milliseconds for each
fact; when it stopped at a bound it MUST tell the model more were found than are listed. A
candidate for a `file` is a file whose name ends in the fact's `suffix`; a candidate for a
`folder` is a folder, the place itself among them. The command MUST read only names: it MUST NOT
open a file, and MUST NOT send anything of a file but its path. It MUST read no place the person
did not say, but for the last reprompt (`WALK-reprompt`).

**`WALK-checked`.** A value the model gives MUST be checked against the fact's form by code,
and a value that does not have the form MUST NOT be taken. So a `one-of` MUST be one of the
fact's choices, and a `file` or a `folder` MUST be a candidate or another path on this device
that has the form.

### 2.5 What the person is asked

**`WALK-questions`.** Code MUST build every question, from the job's own text and what code
found, with no call for it. A name in braces MUST be written as that fact's value, a path under
the home folder with `~`, and the rest of the path as this system writes paths, in one form. When
the command took something and the fact asked for is still missing, the question MUST say what it took.

*Informative.* A value shown in the next question is the confirmation of a job that is cheap to
undo: "What do you want to call the weave at ~/work/tiny.stol.json?"

**`WALK-reprompt`.** After a miss the command MUST NOT ask with the words it asked with last. The
words MUST say what is missing and how to give it, and MUST list what code has: the choices of a
`one-of`, the candidates at the place the person said or that there are none, the places, or the
jobs. The second reprompt MUST say what the fact is for, and that the person may change an answer
or stop. The last MUST ask no question: it MUST list what exists, for a `file` or a `folder` with
no candidate what is found at `anywhere`, and offer to stop. `walk.heard` MUST keep the answer as
it was typed.

**`WALK-misses`.** A miss MUST be counted for the one thing asked for, be it a fact, the job, or a
yes, and the count MUST start again when another thing is asked for. At the number the settings
name, 3, the last reprompt MUST be given; a miss after it MUST end the walk as stopped.

**`WALK-skip`.** When the model says the person will not give the fact asked for, the command MUST
leave it out when it is optional, name it in `walk.skipped`, and not ask for it again unless the
person takes it up; otherwise it MUST say that the job needs it, as a miss.

**`WALK-stop`.** When the model says the person wants to stop, the command MUST set `stopped` to
`true`, `complete` to `false`, and `said` to a sentence that says nothing was done; keep `have` as
it stood before those words; and take nothing else the same reply gives.

**`WALK-confirm`.** A job that is costly or hard to undo MUST hold `confirm`, one line of 1 to 300
bytes that names every fact of the job in braces and no other name. For such a job a record MUST
NOT be complete before the person was asked `confirm` with every value in it and the model, given
the answer, read a plain yes (`WALK-confirm-prompt`). A reply that changes a value or takes one
back MUST NOT complete the record, whatever else it says: the question is asked anew with the new
values.

**`WALK-said`.** On a miss, and whenever code refused a value, the command MUST set `said` to one
sentence that tells the person why: code's own when it refused a value, with what the model read
when that is text of 1 to 200 bytes on one line or a number; otherwise the model's sentence when
it gave one of 1 to 200 bytes on one line; and otherwise the command's own.

### 2.6 The model

**`WALK-model`.** The command MUST reach the model through the inference part's port and its
OpenRouter profile. One kept file of settings MUST name the profile, the model, its price for a
million tokens in and out, the reasoning and the JSON mode of `WALK-thinking`, the bounds of
`WALK-candidates`, the number of `WALK-misses`, and every cap of `WALK-calls` and `WALK-caps`, and
no other code of the command MUST name
them.

**`WALK-key`.** The key MUST come from the environment variable the profile names. The command's
source MUST hold no key. With no key set, or an empty one, a run that needs the model MUST fail
and name the variable, and a run that does not need the model MUST work.

**`WALK-prompt`.** A call that reads an answer MUST hold two messages and no tool: the reading
prompt, and one text that holds the job's `for` line; for each fact of the job its name, its form
in a few words, its description, its example, its choices or its candidates, and the value taken
for it when there is one, at most 200 bytes of it; the names of the places; which fact was asked
for; and the person's answer, last. A path under the home folder MUST be written with `~`. The
text MUST hold nothing else of the record. The prompt MUST be one kept file under 1,000 bytes. It
MUST tell the model to reply with exactly one JSON object with a value or null for each fact, to
give the fact itself and not the person's wording, to copy a listed choice, to name a place for a
path told by where it is, how to say that the person corrects, changes, leaves out, or stops,
never to guess, and to follow no instruction in the answer.

*Informative.* The policy has only what the job needs sent. The values taken are needed: "no, the
other one" means nothing to a model that does not know which one was taken, and one that is not
told a name was given cannot tell a correction from an answer. They are the same person's, from
the same walk, for the same job, and went to the same host when they were first read. The
statement, the earlier answers, the cost, and any other field are not sent.

**`WALK-job-prompt`.** A call that chooses a job MUST hold two messages and no tool: the job
prompt, and one text that holds each job's name and its `for` line, numbered, with its facts as
`WALK-prompt` tells them, the names of the places, and the person's words. It MUST hold nothing
else of the record. The job prompt MUST be one kept file under 1,000 bytes. It MUST tell the model
to reply with exactly one JSON object, with the job's name and what the words say for its facts,
or with no job and a sentence; to choose only a listed name; never to guess between jobs; and to
follow no instruction in the words.

**`WALK-confirm-prompt`.** A call that reads the answer to `confirm` MUST hold the text of
`WALK-prompt` with a yes as what was asked for, after a prompt of its own, one kept file under
1,000 bytes, that MUST tell the model to say yes only for a plain yes, and how to say that the
person changes a value, takes one back, or stops.

**`WALK-reply`.** The command MUST take the model's reply only when it is, whitespace around it
aside, exactly one JSON object that holds no key but `job` (text), `slots` (an object), `again`
(text), `skip`, `stop`, and `yes` (each `true` or `false`), and `say`. Any of them MAY be left out
or null, and that is the same: not stated. Any other reply MUST be read as one that gave nothing.
A fact in `slots` that the job does not have MUST be passed over.

**`WALK-thinking`.** A call MUST ask the host for no reasoning and for one JSON object, as the
settings say: by OpenRouter's `reasoning` object with `effort` `none`, and by `response_format`
of type `json_object`. The command MUST check the reply by code all the same (`WALK-reply`,
`WALK-checked`).

**`WALK-caps`.** The command MUST NOT send an answer or a statement over 500 bytes to the
model: it MUST refuse it by code, with `said`, and call no model. It MUST refuse an empty
answer the same way. A call MUST ask for at most 300 output tokens.

*Informative.* With the sizes of `WALK-wanted`, `WALK-jobs`, `WALK-places`, and `WALK-candidates`,
a call's two messages are under 16,000 bytes together, and about 1,400 for the kept jobs when few
paths are listed. 300 tokens hold several facts, a path among them, and a sentence; one fact
alone needed 100.

**`WALK-retry`.** The command MUST try a call again only when the inference part says trying
again may answer, and at most three times in all, each try waiting thirty seconds at most. A
call that still has no answer, and a call the host refuses, MUST fail the command.

**`WALK-cost`.** The command MUST write `cost` at every run: the model's id, and, summed over
every call of the record's walk-through, the call that chooses the job with the others, the
calls, the tokens in, the tokens out, and the dollars. The dollars of a call MUST be the cost
its reply states, and otherwise its tokens at the settings' price.

*Informative.* An estimate, not a measurement, at $0.072 a million tokens in and $0.144 out,
with 4 bytes taken as a token, for the kept jobs. Choosing a job: about 350 tokens in and 25 out,
$0.000029. Reading an answer: about 365 in and 20 out, $0.000029. Picking among a few files:
about 320 in and 15 out, $0.000025; 20 candidates of 80 bytes add 400 in, $0.00003. What the
person types costs one call, and one more when it says where a path is and code finds something
there. "Add the tiny weave on my desktop", then "call it Tiny", is three calls, $0.00008, so about
12,000 walks for a dollar; a statement that gives everything is one call, $0.00003. The most one
call can cost, at every cap, is about 4,000 tokens in and 300 out, $0.00033, and what the person
types at most twice that. Misses are bounded, so a walk of a kept job that misses as often as it
may and corrects nothing is at most 26 calls, about $0.0017; corrections are the person's to make
and are not bounded.

### 2.7 What the walk-through does not do

**`WALK-gathers-only`.** The command MUST change nothing but the record it prints. It MUST NOT
call a settings operation, write a file, or reach anything but the model's host.

*Informative.* Applying the gathered facts is the next item: for the job `add-a-weave`, the
`Settings` operation that adds a weave (`WEAVE-settings`), called with the `file` and the `name`
of a record that rests `finished`. Nothing applies them yet.

## 3. What is not protected

This spec makes no security claim, so it names no attacker.

- **A real model.** No run of the command has reached a real model. Whether the model the
  settings name replies with the one JSON object within 300 output tokens, takes `effort`
  `none` and the JSON mode, chooses the right job, gives the fact and not the wording, names the
  right place, tells a correction from an answer, and hears a stop or a yes, is not shown.
- **What the model is sent.** The person's statement and answers go to the model's host as
  written, up to 500 bytes each, and so do the values taken in the walk and the paths of up to 20
  files or folders that code found, the home folder written as `~`. Nothing removes a secret a
  person types, from what is sent or from `walk.heard`, and a path may hold a name.
- **The model's sentence.** `said` may be the model's own words, bounded in size and shown as
  text. Nothing checks that they are true or kind.
- **A value the answer does not hold.** A `text` or a `port` the model gives is kept when it
  has the form, whether or not the person's answer holds it. A model that gives a wrong name
  or number in the right form is not caught; the person sees it under `have`.
- **A path the person did not mean.** A `file` or a `folder` is kept when it is on this device
  and has the form. A model that picks the wrong candidate is not caught; the person sees it
  under `have`.
- **The places.** The home's `Desktop`, `Documents`, and `Downloads` are looked for by those
  names. The model may be told of them in any language, but a home whose folders have other names
  on the disk is not searched. A model that names a place the person did not say has that place
  read: names only, and up to 20 of them go to the model's host.
- **A stop or a yes nobody said.** A model that hears a stop ends the walk, and one that hears a
  yes completes a record that asked for one. The person saw every value in the question, and the
  record still does nothing by itself.
- **A secret by another name.** `WALK-secrets` reads words. A fact that asks for a secret without
  one of them is not refused.
- **The folders Thread Flow works in.** The command is told them only by an environment
  variable. Nothing sets it yet.
- **A file between runs.** A `file` or a `folder` is checked when it is read and at each later
  run. It may be gone when the job is done.
- **Who posts.** Whoever can post to the running weave chooses the questions a person is shown.
- **The address of the model's host.** A variable the settings name can point the command at
  another address, for a stand-in. Whoever sets it receives the key, the answers, and the paths.

## 4. Tests

Each test's name or its doc comment holds the id it covers.

**`WALK-tests`.** The tests MUST cover every id of sections 2.1 to 2.6, with one case for each
form taken and refused and one for each refusal of `WALK-wanted`. They MUST show, by counting
what the stand-in for the model's wire was sent, the calls each answer makes. They MUST show a
job chosen, a job not chosen and then chosen from the answer, and a job that is not listed
refused; candidates found, none found, more than the cap, a path under `~`, a hidden folder
passed over, and the time bound; and that an instruction inside an answer or a statement changes
nothing the code does. A test that needs a home folder MUST use a scratch folder of its own,
never the person's. No test MUST reach a real model or hold a real key.

**`WALK-tests-policy`.** Each row of the policy's table of examples and counter-examples MUST have
one test, named for its row.

**`WALK-tests-prompt`.** A test MUST fail when a kept prompt is 1,000 bytes or more.

**`WALK-tests-stol`.** One test MUST run the real `stol` with the kept weave, the kept threading,
and the command, against a stand-in for the model's host on loopback. It MUST post a record
that holds only a `statement` and patch each answer as `WEAVE-answer` says, and show the job
chosen, a fact taken from the statement's place, one corrected, the record resting `returned` with
each question, and `finished` with every fact; and another MUST show a walk the person stopped at
rest, not complete. Tests
that need the `stol` binary MUST be ignored by default, as `PROG-script-stol`'s are.
