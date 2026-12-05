# The specification of thread-flow's domain

**Reader.** Anyone who builds or tests a component of thread-flow that reads or changes tasks,
with no earlier knowledge of thread-flow. After reading, they can write such a component, or
its tests, so that it treats tasks as every other component does.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them,
and stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4.
The Summary and sections 1 and 3 are informative: they explain, and require nothing. Every
paragraph marked *Informative* is informative too, and so is every example.

## Summary

thread-flow is a program that keeps one person's work as tasks. A task is one piece of work
that someone asked for and someone does: the person, or an AI program that acts for the person.
Each task carries the promise between those two, and the promise passes through named states:
asked for, promised, reported done, accepted, and five ways off that path.

Tasks tie together in two ways. A task can be a part of a larger task, and a task can wait on
another task's result. From those ties thread-flow works out which tasks work can go on with,
and in which order.

thread-flow stores no task as such. It stores every change in the order made, and each change
records its writer and its time. Before a component answers a question about tasks, and before it checks a
new change, it builds the tasks from every stored change. This doc states the rules
that every component of thread-flow keeps when it reads or makes such a change. A component,
such as the [cli](02-cli.md), has its own specification.

The stored changes, and nothing else, are the record: thread-flow works
out a task's level, its readiness, and its place in the order, and never stores them.
That costs a rebuild of every task for each answer and each check.

## 1. Words

| word | meaning here |
|---|---|
| person | the one human whose tasks thread-flow keeps |
| character | a program that acts for the person, using an AI model; it has a name |
| task | one piece of work; `TASK-holds` lists what a task holds |
| text | what a task's work is, in words |
| terms | a task's text, with the time the work is due when there is one |
| result | a short text that the doer gives when reporting the work done |
| doer | who does a task's work: the person, a character, or nobody; the field's term is performer |
| requester | who asked for a task's work: the writer of the entry that added the task |
| promise | what stands between a task's requester and its doer |
| side | one of the two ends of a promise: the doer's, or the requester's |
| state | where a task's promise stands; one of ten names |
| move | one change of a task's state, which the doer or the requester makes; a state transition |
| counter | the doer's move that answers a request with other terms |
| offer | the terms a counter puts forward in place of the task's own |
| ended | said of a task whose state no move can change |
| mark | who judges a task's result: a test, the larger task, or the person |
| timer | a clock that another component sets on a task, for the time its work is due |
| link | a tie from one task to another; its kind is *part of* or *waits on* |
| larger task | the task that another task is part of; that other task is its smaller task |
| cycle | a chain of links that leads from a task back to itself |
| level | the count of larger tasks over a task |
| ready | said of a task that work can go on with |
| priority | a whole number, below zero included, that the person gives a task to put it before others |
| sort | what an AI model found about a task's steps: concrete, abstract, or not sorted |
| model time | the time AI models have spent on a task, in milliseconds |
| use | what one model request for a task used: the model, the serving provider, the usage, and the cost |
| usage | what some model requests used: their counts of tokens and of requests, their cost in millionths of a dollar (USD), the part of the cost that is a list price, and the requests whose cost nobody knows |
| change | one thing that happens to the tasks: a new task, a link, a move, a use, and twenty-four more kinds |
| evidence | a pointer a person can open: a file at a revision and lines, a requirement or decision id present in a folder, or a command and the digest of its output |
| entry | one change, which records its writer and its time |
| writer | who made an entry: the person, or a character by name |
| persistence | what keeps every entry, in order |
| graph | the tasks and their links, as the entries build them |

## 2. Requirements

In the requirements, *thread-flow* stands for every component of thread-flow that reads or
changes tasks.

### 2.1 How the changes make the tasks

*Informative.* Persistence holds entries and no task. This section says how thread-flow gets
the tasks from the entries, which the field calls event sourcing. The sections after it give
the rules that each kind of change follows.

**`TASK-replay`.** thread-flow MUST work the tasks out from persistence's entries by these
steps, and in no other way.

1. Start with no task and no link.
2. Take persistence's entries in the order it keeps them.
3. Apply each entry's change to the tasks and links so far. `TASK-entry` says what each kind
   of change does, and `TASK-holds` says what a task then holds.
4. Stop at an entry whose change `TASK-applies` refuses, treat persistence as broken, and go
   no further.

The tasks and links that stand after the last entry MUST be thread-flow's tasks; this doc
calls them the graph. Persistence with no entry MUST give a graph with no task.

**`TASK-when`.** thread-flow MUST build the graph, as `TASK-replay` says, at two moments:
before it answers a question about tasks, and before it checks a change under `TASK-refused`.
It MUST build from every entry persistence holds at that moment. It MUST NOT answer or check
from a graph that it built for an earlier answer or an earlier check.

*Informative.* A component that runs once for one answer or one change, such as the
cli, builds the graph once in each run. A component that keeps running
builds the graph again for each answer and each check.

**`TASK-entry`.** thread-flow MUST make every change to the tasks as one entry. An entry MUST
hold its writer, its time in UTC, and exactly one change, of one of these kinds.

| the change | what it holds | what it does |
|---|---|---|
| add | terms, a doer, a mark | adds a task (`TASK-new`) |
| draft | terms, a doer, a mark, evidence, and the character that proposed it | adds a task as a draft (`TASK-new`, `TASK-evidence`) |
| link | the task it runs from, a kind, the task it runs to | adds a link (`TASK-links`) |
| move | a task, the side that moves, the move | changes the state (`TASK-moves`) |
| counter | a task, an offer | the doer's counter (`TASK-counter`) |
| report done | a task, a result | the doer's report (`TASK-result`) |
| lapse | a task | a timer ran out (`TASK-lapse`) |
| hand over | a task, a doer | the task goes to another doer (`TASK-hand-over`) |
| sort | a task, and one of concrete, abstract, or not sorted | records what a model found about the task's steps |
| priority | a task, and a signed 64-bit whole number or nothing | sets the person's priority, or takes it away |
| spend | a task, a time in milliseconds | adds to the model time the task has cost; the sum stops at 18,446,744,073,709,551,615 |
| use | a task, the run that made the request, the model, the serving provider, the service tier, the usage, and the cost | adds to what the task's model requests used; each sum stops at 18,446,744,073,709,551,615 |
| brief | a task, and a text | puts the text in place of the task's brief |
| needs | a task, and a list of needs | puts the list in place of the task's needs (`TASK-needs`) |
| drop | a task | the task's doer leaves it (`TASK-drop`) |
| retitle | a task, and a text | puts the text in place of a draft's title (`TASK-retitle`) |
| scripts | a task, and a list of scripts | puts the list in place of the task's scripts (`TASK-scripts`) |
| practice | a task, and the practice's id, the practice's version, and the routine's id | records the practice and routine version that made the task (`PRAC-card`) |
| assign | a card, a doer, a role, and a rule | offers the card to the doer (`ASG-one`) |
| block | a card, and the rule that names the need nobody met | records that no doer could take the card (`ASG-one`, `DSP-blocked`) |
| claim | a card, and the step it takes | moves an offered assignment to claimed, or a claimed one to running (`ASG-claim`) |
| wait | a card, what it waits on, a deadline, and a next check | puts the card in its one wait (`ASG-wait`) |
| wake | a card, and where it goes | takes a waiting card to running, finished, or failed (`ASG-wake`) |
| finish | a card | ends its assignment with the work |
| fail | a card | ends its assignment without the work |
| release | a card | its doer gives the assignment back |
| gate | a card, a folder, a head sha, an outcome, and the end of the gate's output | records the folder's gate as green or red (`GATE-run`) |
| merge | a card, a folder, a branch, and a sha | records a merge on the folder's default branch (`MERGE-once`) |
| retract | an entry's place, and a reason or none | undoes that entry (`TASK-retract`) |

The eight changes from assign to release change an assignment, not a task;
[`specs/03-service.md`](03-service.md) says what `ASG-one`, `ASG-claim`, `ASG-wait`, and
`ASG-wake` require of them. They change no task and no link, so `TASK-replay` applies them to the
graph and changes nothing in it. A gate and a merge change no task either: they are records the
core keeps about the card.

**`TASK-holds`.** thread-flow MUST keep these sixteen things for every task, with its links,
and nothing else. When an add makes the task, thread-flow MUST give each of the sixteen the
value in this table. From then on thread-flow MUST let only the changes this table names set
it, MUST keep the value that the last of them left, and MUST NOT take any of the sixteen from
anywhere but the entries.

| a task's | its value when an add makes the task | the changes that set it from then on |
|---|---|---|
| number | the count of tasks that the earlier entries added | none |
| terms | the terms the add or the draft holds | a move that accepts a counter, which puts the offer in their place (`TASK-counter`); retitle, which changes the text of a draft's terms |
| doer | the doer the add or the draft holds | hand over; drop, which leaves nobody |
| requester | the writer of the entry that holds the add | none |
| mark | the mark the add holds | none |
| state | `requested` after an add, `draft` after a draft | move, counter, and report done, by the table of `TASK-moves`; lapse (`TASK-lapse`); hand over, to `requested`, except that a draft stays a draft |
| offer | none | counter puts one; a move that accepts or withdraws, and a lapse, drop it (`TASK-counter`) |
| result | none | report done (`TASK-result`) |
| sort | concrete with the mark `check`, and not sorted with any other | sort |
| priority | none | priority |
| model time | 0 milliseconds | spend, which adds to it |
| usage | no requests and no cost | use, which adds to it |
| scripts | none | scripts |
| brief | empty | brief |
| needs | none | needs |
| evidence | none after an add, and the pointer after a draft | none: it is fixed when the draft is added |

**`TASK-needs`.** A need MUST hold 1 to 200 bytes, with no control character, and a task MUST
hold no need twice. thread-flow MUST refuse a needs change that breaks either, and keep
nothing of it.

**`TASK-evidence`.** A task's evidence MUST be a pointer of 1 to 500 bytes of UTF-8 with no
control character. It MUST be set when a draft is added and MUST stay through every later
change. A draft whose entry records a character as its author MUST carry evidence, or
thread-flow MUST refuse the change and keep nothing. A draft the person adds alone MAY carry
none. A pointer MUST resolve at the revision it names, and a pointer that does not resolve
MUST be refused with the pointer named. A model's confidence is not evidence.

**`TASK-drop`.** A drop MUST leave the task with nobody as its doer. When the task's state is
`requested`, `countered`, `promised`, or `reported-done`, a drop MUST also bring it back to
`requested`, on the terms in force; a draft MUST stay a draft, and an ended task MUST stay
ended.

**`TASK-retitle`.** A retitle MUST apply only while the task's state is `draft`, and MUST then put
its text in place of the text of the task's terms, and keep the due time. A text MUST hold
1 to 1,000 bytes, as `TASK-terms` has it. thread-flow MUST refuse a retitle of a task in any
other state, and change nothing.

**`TASK-scripts`.** A script MUST have a name of 1 to 40 bytes, each a lowercase letter, a
digit, or `-`; a kind, `local` or `build`; and a command line of 1 to 32 words, each word 1 to
1,000 bytes with no control character. A task MUST hold at most 20 scripts, and no two with one
name. thread-flow MUST refuse a scripts change that breaks any of these, and keep nothing of it.

A task's links MUST be the links that changes of the kind link added, and no other.

*Informative.* An example, with persistence holding three entries.

| the entry | its change | task 0 after it |
|---|---|---|
| 0 | add, by the writer `person`, with the text `write the help`, the doer `haiku`, and the mark `person` | state `requested`, doer `haiku`, requester `person`, no result |
| 1 | move, where the doer promises | state `promised` |
| 2 | report done, with the result `the help has 46 lines` | state `reported-done`, result `the help has 46 lines` |

Persistence holds those three entries and no task. Reading task 0 means applying the three in
order, which gives a task that `haiku` reported done.

**`TASK-applies`.** thread-flow MUST refuse a change, and change nothing, for the first of these
reasons that holds.

1. The change is not an add, and names a task that does not exist. For a link,
   `TASK-links-refused` gives this reason.
2. The change is a plain move whose move is counter or report done; each has its own kind of
   change.
3. `TASK-moves` refuses the move, the counter, or the report.
4. `TASK-links-refused` refuses the link.
5. `TASK-hand-over` does not allow the hand-over.
6. The change is a retitle, and `TASK-retitle` does not allow it.
7. The change is a draft whose author is a character and it carries no evidence, or its
   evidence does not resolve at its revision (`TASK-evidence`).

Every other change MUST apply. An assignment change always applies to the graph and changes
nothing in it; `ASG-derived` says when the assignment ledger refuses one.

### 2.2 A task

**`TASK-number`.** thread-flow MUST number tasks from 0, in the order the entries add them, and
MUST NOT remove a task or use a number twice. A task number MUST fit an unsigned 64-bit
integer: 18,446,744,073,709,551,615 at most.

**`TASK-terms`.** thread-flow MUST refuse a text shorter than 1 byte or longer than 1,000 bytes
of UTF-8. A task's terms MUST hold its text and, when the work has one, its due time in UTC.

**`TASK-doer`.** thread-flow MUST give every task one doer: the person, one character by name, or
nobody. A task whose doer is nobody never gets done until someone takes it.

**`TASK-requester`.** thread-flow MUST give every task one requester: the writer of the entry
that added the task, which is the person or one character by name. A task's requester MUST stay
the same through every later change, a hand-over included.

**`TASK-mark`.** thread-flow MUST give every task one mark: `check`, for a test that a program
runs; `larger-task`, for the larger task over it; or `person`.

**`TASK-new`.** A new task MUST have the state `requested` when an add made it, and `draft` when
a draft made it; and no result, no priority, and no model
time spent. A new task with the mark `check` MUST have the sort concrete, and any other new
task MUST be not sorted.

### 2.3 States and moves

**`TASK-states`.** thread-flow MUST give every task exactly one of ten states: `draft`,
`requested`, `countered`, `promised`, `reported-done`, `accepted`, `declined`, `withdrawn`, `released`, or
`lapsed`. thread-flow MUST treat a task as ended when its state is `accepted`, `declined`,
`withdrawn`, `released`, or `lapsed`.

**`TASK-moves`.** thread-flow MUST allow a move only from a state that this table names for
it, MUST leave the task in the state the table gives, and MUST refuse every other move. A
refused move MUST change nothing.

| the state | the doer's moves | the requester's moves |
|---|---|---|
| `draft` | none | ask, to `requested`; withdraw, to `withdrawn` |
| `requested` | promise, to `promised`; decline, to `declined`; counter, to `countered` | withdraw, to `withdrawn` |
| `countered` | none | accept, to `promised`; withdraw, to `withdrawn` |
| `promised` | report done, to `reported-done`; release, to `released` | withdraw, to `withdrawn` |
| `reported-done` | none | accept, to `accepted`; reject, to `promised` |

*The forge's accept.* A code card's accept also reads its gate evidence before the move is written: the last `Gate` entry for the card's folder must be green and for the place's head (`GATE-fresh` in `specs/03-service.md`). The merge is that accept, keyed by `(folder, branch, sha)` (`MERGE-once`). This evidence does not add a state to this table and does not change the move it names.

**`TASK-counter`.** A counter MUST carry an offer. When the requester accepts a counter,
thread-flow MUST make the offer the task's terms. When the requester withdraws, or a timer
runs out, thread-flow MUST drop the offer.

**`TASK-result`.** The doer's report of finished work MUST carry a result, so the move to
`reported-done` MUST come as a change of the kind report done and never as a plain move.
thread-flow MUST keep the result through a reject, and MUST put a later report's result in its
place.

**`TASK-lapse`.** When a timer on a task runs out, thread-flow MUST set the state `lapsed`,
unless the task has ended. A lapse on an ended task MUST apply and MUST change nothing.

**`TASK-hand-over`.** thread-flow MUST allow a task to go to another doer only while its state
is `draft`, `requested`, `declined`, `released`, or `lapsed`. A task that was `requested`,
`declined`, `released`, or `lapsed` MUST then be `requested` again, on the same terms; a draft MUST
stay a draft, with its new doer. The task MUST keep its result, its sort, its priority, and its
model time. thread-flow MUST allow a hand-over to the doer the task already has.

*Informative.* The states and moves follow the conversation for action of Winograd and Flores,
as a state machine. The path most tasks take is `requested`, `promised`, `reported-done`,
`accepted`.

### 2.4 Links

**`TASK-links`.** A link MUST run from one task to another, with one of two kinds. *Part of*
runs from a smaller task to its larger task. *Waits on* runs from a task to the task whose
result it needs. thread-flow MUST NOT remove a link.

**`TASK-links-refused`.** thread-flow MUST refuse a link for the first of these reasons that
holds, and a refused link MUST change nothing.

1. A task the link names does not exist; the task the link runs from comes first.
2. The link runs from a task to itself.
3. The graph already has that link, of that kind.
4. The link is of the kind *part of*, and its task already has a larger task.
5. The link would close a cycle, with links of both kinds followed from start to end.

### 2.5 Level, readiness, and order

**`TASK-derived`.** thread-flow MUST work out a task's level, its readiness, and the
order of ready tasks from the graph that `TASK-when` builds, and MUST NOT store them.

**`TASK-level`.** A task's level MUST be the count of larger tasks over it, up to the top: 0
for a task that is part of none.

**`TASK-ready`.** thread-flow MUST treat a task as ready when the task has not ended and every
task it waits on is `accepted`.

**`TASK-waiting`.** The count of tasks that wait on a task MUST follow links of the kind *waits
on* only. It MUST take in every task that waits on the task directly or through other tasks,
each once. It MUST leave out each task that has ended, and MUST still take in the tasks that
wait through an ended one.

**`TASK-order`.** thread-flow MUST order ready tasks by three keys. A task with a priority
comes before a task with none, a priority below zero included, and a larger priority before a
smaller. Between equals, the task
with the larger count of `TASK-waiting` comes first. Between equals again, the lower number
comes first.

### 2.6 Persistence

**`TASK-retract`.** A retraction MUST be an entry of its own. Its kind is `retract`, it names an
entry by that entry's place in the log, and it carries a reason or none. A retraction undoes one
entry. thread-flow MUST refuse a retraction, and change nothing, for the first of these reasons
that holds.

1. The log holds no entry at that place, or the place is the retraction's own.
2. A character wrote the entry it names. A person retracts what their own answer wrote.
3. Every task the named entry changed already stands as it stood before that entry, so the
   person has retracted it. No change undoes a retraction.
4. A later entry changed a task the named entry changed, either directly or by a link.

Every other retraction MUST apply. It MUST leave the graph as it stood before the entry it
names.

*Informative.* A retraction changes no task's number: it undoes a change to a task, and the
entries before the one it names stand as they were (`TASK-number`). The voice vocabulary it
serves is `VOICE-retract`.

**`TASK-refused`.** thread-flow MUST check a change against the graph before it adds the entry,
and MUST NOT add an entry for a change that `TASK-applies` refuses.

**`TASK-store`.** Persistence MUST only add entries, MUST keep them in the order added, and MUST
give each back equal to the entry a writer added. When persistence cannot keep an entry, it MUST
refuse the whole entry and stay unchanged. Persistence MUST keep an entry's time to the
nanosecond.

**`TASK-store-shape`.** Persistence MUST record the shape of what it holds. When persistence
opens, it MUST bring an older shape forward by running each migration after that shape in order,
MUST keep every entry it already holds, and MUST refuse a shape newer than this build knows.

*Informative.* Persistence's file format belongs to persistence's own
specification. Persistence in a file cannot keep a time before 1970, or a number over
9,223,372,036,854,775,807, and refuses an entry that holds one. A migration is one step from one
shape to the next. A new shape adds one step to the end of the list, and an old step never
changes.

## 3. What is not protected

This doc makes no security claim, so it names no attacker. Its requirements protect the
tasks from a change that breaks the rules of section 2, whoever writes it, as long as every
writer goes through `TASK-refused`. They do not protect these.

- **A writer's name is the writer's own word.** An entry carries no proof of who wrote it.
- **Who makes a move.** A move records the side that makes it, the doer's or the requester's.
  A task records its doer and its requester, and none of the requirements ties a move's side
  to the writer of its entry.
- **Two writers at the same moment.** `TASK-refused` checks a change against the graph, and
  then adds the entry. None of the requirements asks for a lock across those steps, so two
  writers at one moment can both pass the check, and the second entry then breaks persistence
  under `TASK-replay`.
- **The mark.** thread-flow records who judges a result, and nothing here holds a move to it.

## 4. Tests

**`TASK-tests-cover`.** thread-flow's tests MUST cover every id of section 2, each cell of the
table in `TASK-moves`, each reason of `TASK-links-refused`, and each kind of change in
`TASK-entry`. Each test's name or its doc comment MUST hold the id it covers.

**`TASK-tests-every-store`.** One set of tests for `TASK-store` MUST run against every persistence
implementation: the one in memory, and the one in a file.

**`TASK-tests-mutation`.** The repo's full run, `cargo xtask check`, MUST pass. It includes a mutation
test: a tool changes each line of the code in turn, and at least one test MUST fail for each
change.
