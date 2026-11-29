# The specification of thread-flow's cli

**Reader.** Anyone who builds, tests, or runs thread-flow's cli, with no
earlier knowledge of it. After reading, they can write the cli, write its tests, or run it
correctly.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them,
and stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4.
The Summary and sections 1 and 3 are informative: they explain, and require nothing. Every
paragraph marked *Informative* is informative too, and so is every example.

## Summary

thread-flow keeps a person's tasks, where a task is one piece of work that someone asked for
and someone does. Its cli is the small binary named `thread-flow-cli`, of the kind
the field calls a "CLI": someone runs it by typing its name and a few arguments in a shell. AI
coding sessions run it, to find the work that is theirs and to record what they do about a
task. The person the tasks belong to never types it.

One run of the cli does one thing. It adds a task, ties two tasks together, records one
step in a task's progress, such as "promised" or "reported done", or reads. It prints one
short answer, and ends with an exit status, a number that says whether the run worked.

The cli takes fourteen subcommands, and options anywhere on
the command line. Every run that changes something prints one line that says what is now true.
Every error message is one plain sentence that names the next step. The exit status tells a
mistaken command line from a refused change and from failed persistence. The cli is
strict: it refuses whatever it does not know, and it offers no output in JSON, a format for
programs. An AI model knows nothing about thread-flow from its training, so the cli's help
and its error messages have to hold everything a session needs.

## 1. Words

Every word that the [domain specification](01-domain.md), section 1, defines keeps its meaning here:
task, doer, requester, state, move, side, link, entry, persistence, and the rest. This cli's own
words follow, each with the field's standard term where it has one.

| word | meaning here |
|---|---|
| cli | thread-flow's command line, the binary `thread-flow-cli` |
| session | an AI coding session, which runs the cli in the name of the person or of one character |
| run | one invocation of the cli, from its start to its exit |
| command line | everything typed for one run, after the cli's name |
| argument | one string of the command line, as the shell hands it to the cli |
| subcommand | the argument that names what a run does, such as `promise` |
| option | an argument that starts with dashes, such as `--store`; most options take a value |
| operand | an argument that is neither the subcommand, nor an option, nor an option's value |
| caller | who a run says it comes from: the person, or a character by name |
| standard output, standard error | the two streams the cli prints to |
| standard input | the stream the cli can read from |
| output | what a run prints to standard output |
| exit status | the number a run ends with |
| error | what stops a run from doing what its command line asked |
| error message | the one line the cli prints for an error |
| note | one line that tells the caller something about a run that worked |
| help | the fixed lines that explain the cli, which `--help` prints |
| control character | a character that prints nothing and steers a terminal, such as escape |

## 2. Requirements

### 2.1 Tasks and persistence

**`CLI-tasks`.** Whenever the cli reads or changes tasks, it MUST keep the requirements of
the [domain specification](01-domain.md), section 2.

**`CLI-entry`.** A run that changes tasks MUST add exactly one entry. The entry's writer MUST
be the caller, its time MUST be the system's clock, and its change MUST be the one this table
gives for the subcommand.

| the subcommand | the change, as the domain specification names it |
|---|---|
| `add` | add, with its text, its doer, and its mark, and with no time due |
| `link` | link |
| `promise`, `decline`, `release` | move, by the doer's side |
| `withdraw`, `accept`, `reject` | move, by the requester's side |
| `counter` | counter, with an offer that holds the text and no time due |
| `done` | report done |

**`CLI-error-adds-nothing`.** A run that ends with an error MUST NOT add an entry.

**`CLI-store-made`.** When persistence's path names no file, the cli MUST make persistence
there. The cli MUST take the path as the name of a file and as nothing else. The software
that keeps persistence can give a path another meaning: `:memory:` for persistence kept in memory,
or a path that starts with `file:` for an address with options. For such a path the cli
MUST use the file of that name, and when it cannot, persistence does not open. It MUST NOT say
that a change happened when no file keeps the change.

**`CLI-read-only`.** `show`, `next`, `help`, `--help`, and `--version` MUST NOT add an entry.

*Informative.* The cli writes five of the ten kinds of change that `TASK-entry` defines. It
applies the other five, such as a priority, when it finds them in persistence, and has no
subcommand that writes them.

### 2.2 Reading the command line

**`CLI-shape`.** The cli MUST read the command line as `[OPTIONS] SUBCOMMAND [OPERANDS]`.
It MUST take as the subcommand the first argument that is neither an option nor an option's
value. It MUST know fourteen subcommands, each matched exactly and in lower case: `add`,
`link`, `promise`, `decline`, `release`, `withdraw`, `accept`, `reject`, `counter`, `done`,
`show`, `next`, `usage`, and `help`.

**`CLI-subcommands`.** The cli MUST do the following for each subcommand.

- `add WHAT` adds a task with the text `WHAT`. Its doer is the `WHO` of `--doer`, and the person
  without that option. Its mark is the `WHEN` of `--when`, one of `check`, `larger-task`, or
  `person`, and `person` without that option. Any caller may add a task for any doer.
- `link N part-of M` makes task N a part of task M. `link N waits-on M` makes task N wait on
  task M.
- `promise N`, `decline N`, `release N`, `withdraw N`, `accept N`, and `reject N` each make
  that move on task N.
- `counter N WHAT` makes a counter on task N with the offer `WHAT`.
- `done N RESULT` reports task N done with the result `RESULT`.
- `show N` prints task N.
- `next` prints the ready tasks.
- `usage` prints what the models cost.
- `help` prints the help.

**`CLI-options`.** The cli MUST know seven options: `--store PATH`, `--as WHO`,
`--doer WHO`, `--when WHEN`, `--limit N`, `--help` with the short form `-h`, and `--version`
with the short form `-V`. It MUST accept an option anywhere on the command line: before the
subcommand, between operands, or after them. It MUST take an option's value from the next
argument, whatever that argument looks like, or from the rest of the same argument after `=`,
as in `--doer=haiku`.

**`CLI-options-strict`.** The cli MUST treat each of these as an error, and MUST NOT guess
a near option.

- An option that the cli does not know.
- An option given twice.
- An option with no value.
- An option that the subcommand does not use. `--doer` goes with `add` and `next`, `--when`
  with `add`, and `--limit` with `next`.

**`CLI-end-of-options`.** The cli MUST treat the argument `--` as the end of the options,
and every later argument as an operand. Before `--`, it MUST treat an argument that starts
with a dash as an option, except `-` alone and except an option's value.

**`CLI-text`.** The cli MUST take `WHAT` and `RESULT` each as one operand, and MUST hold it
to the size that `TASK-terms` gives a text. It MUST accept a text of white space alone. It MUST
treat as an error a text that holds a control character other than a line break or a tab, and
an argument that is not UTF-8. It MUST check a text in this order: empty, too long, a control
character.

**`CLI-stdin`.** When the operand for a text is `-`, the cli MUST read the text from
standard input to its end. It MUST turn each pair of carriage return and line break into one
line break, MUST drop one line break at the end, and MUST then hold the text to `CLI-text`. No command line
can give a text of `-` alone.

**`CLI-numbers`.** The cli MUST take `N` and `M` as task numbers: digits only, with zeros
in front allowed, and no larger than `TASK-number` allows.

**`CLI-names`.** The cli MUST take `WHO` as `person`, or as a character's name of 1 to 100
bytes with no white space and no control character.

**`CLI-env`.** The cli MUST take persistence's path from `--store PATH`, and without that
option from the environment variable `THREAD_FLOW_STORE`. It MUST take the caller from
`--as WHO`, and without that option from the variable `THREAD_FLOW_AS`. It MUST count an empty
`--store`, an empty `--as`, an empty variable, and a variable that is not UTF-8 as not given.
It MUST treat as an error a
run of any subcommand but `help` that has no persistence path or no caller.

**`CLI-no-prompt`.** The cli MUST NOT ask the caller a question, MUST NOT open an editor,
and MUST NOT read standard input except under `CLI-stdin`.

**`CLI-order`.** The cli MUST report one error at most for a run: the first that holds, in
this order.

1. `CLI-help` takes precedence over every later step, an error in the command line included.
   The subcommand `help` counts here, whatever else the command line holds. For this step
   and the next, an option that the cli does not know takes no value.
2. `CLI-version` takes precedence over every later step.
3. An argument is not UTF-8, or an option is unknown, appears twice, or has no value. The
   cli takes the leftmost.
4. The subcommand is missing or unknown.
5. Among the subcommand's own arguments, an option does not go with the subcommand, an operand
   is missing, an operand is one too many, or a value is bad. The cli takes the leftmost.
6. The persistence path is not given. Then the caller is not given. Then the caller's name is bad.
7. Standard input fails under `CLI-stdin`, or the text it gives is bad.
8. Persistence does not open, or its entries do not build a graph (`TASK-replay`).
9. The task does not exist. Then the caller may not make the move (`CLI-who`). Then
   `TASK-moves` or `TASK-links-refused` refuses the change.

### 2.3 Help and version

**`CLI-help`.** When `--help` or `-h` appears as an option before `--`, or when the subcommand
is `help`, the cli MUST print the help to standard output, MUST end with exit status 0,
and MUST NOT open a persistence file or need a caller. The help MUST be these lines and nothing else.

```text
thread-flow-cli records tasks and the promises made about them.

usage: thread-flow-cli [--store PATH] [--as WHO] SUBCOMMAND [OPERANDS]

A task is work that a requester asks for and a doer does. Its state moves:
requested, promised, reported-done, accepted. A task can also be
countered, declined, withdrawn, released or lapsed.

read:
  next [--doer WHO] [--limit N]   the tasks that can be worked on, first one first
  show N                          one task, what it is part of, and what it waits on
  usage                           what the models cost, by key, character, and card

ask for work:
  add WHAT [--doer WHO] [--when check|larger-task|person]
  link N part-of M                task N is a part of task M
  link N waits-on M               task N cannot start until task M is accepted

the doer's moves:
  promise N         take the task on
  decline N         say no to it
  counter N WHAT    offer other terms
  done N RESULT     report it done, with a short result
  release N         give up a promise

the requester's moves:
  accept N          accept a result, or a counter
  reject N          send a result back; the task is promised again
  withdraw N        take the request back

N and M are task numbers. WHAT and RESULT are one text of 1 to 1000 bytes:
quote it, or give - to read it from standard input. An option may appear
anywhere, and -- ends the options.

  --store PATH   the persistence, a file; or set THREAD_FLOW_STORE
  --as WHO       the caller: person, or a character's name; or set THREAD_FLOW_AS
  --help         this help
  --version      the cli's version

example, with both variables set:
  thread-flow-cli next --doer haiku
  thread-flow-cli promise 3
  thread-flow-cli done 3 "the list draws, and cargo test passes"

exit status: 0 done. 1 the tasks' rules refused the change; change the command.
2 the command line could not be read; see this help. 3 persistence failed; tell
the person.
```

**`CLI-version`.** When `--version` or `-V` appears as an option before `--`, the cli MUST
print its name, a space, and its version to standard output, as in `thread-flow-cli 0.1.0`. It
MUST end with exit status 0, and MUST NOT open persistence or need a caller.

**`CLI-no-subcommand`.** The cli MUST treat a command line with no subcommand as an error,
with exit status 2.

### 2.4 Output

**`CLI-streams`.** The cli MUST print a run's output to standard output. It MUST print an
error message or a note to standard error, as one line that starts with `thread-flow-cli: `. It
MUST NOT print color. When a write to either stream fails, the cli MUST go on without
that output, MUST NOT print the inner form of an error, and MUST end with the exit status
that the run has without the failed write.

**`CLI-says-what-changed`.** A run that changes tasks MUST print one line of output that says
what is now true. `add` MUST print the new task's number and state, as in `task 7: requested`.
A move, a counter, or a report MUST print the task's number and its new state, as in
`task 3: promised`. `link` MUST print the link, as in `task 2: part-of 0` or
`task 2: waits-on 1`.

**`CLI-state-names`.** The cli MUST print a state as its name in `TASK-states`, letter for
letter.

**`CLI-one-line-text`.** In everything it prints, the cli MUST print a text or a name on
one line: a backslash as `\\`, a line break as `\n`, a tab as `\t`, a carriage return as
`\r`, and every other control character as `\u{1b}`, with that character's own code between
the braces as lower-case hexadecimal. A name is a doer's, a requester's, or a caller's.
In `PATH` and in `REASON` the cli MUST print each control character the same way, and a
backslash as itself.

**`CLI-show`.** `show N` MUST print these lines, in this order, and no others.

1. The first line is `task N: TEXT`.
2. The second line is `state: STATE`.
3. The third line is `doer: WHO`, with `person` or the character's name.
4. The fourth line is `requester: WHO`, with `person` or the character's name.
5. The fifth line is `done when: MARK`.
6. The sixth line is `level: COUNT`.
7. The seventh line is `ready: yes` or `ready: no`.
8. A line `offer: TEXT` follows only while the state is `countered`.
9. A line `result: TEXT` follows only when the task has a result.
10. A line `part of M: TEXT` follows for each larger task up to the top, the nearest first,
    with that task's number and text.
11. A line `waits on M, STATE, result: TEXT` follows for each task this one waits on, in the
    order linked. The line MUST end with `what: TEXT` when that task has no result.
12. A line `has part M, STATE, result: TEXT` follows for each task that is part of this one, in
    the order linked. The line MUST end with `what: TEXT` when that task has no result.

*Informative.* An example of `show 2`:

```text
task 2: draw the list
state: reported-done
doer: sonnet
requester: person
done when: person
level: 1
ready: yes
result: the list draws
part of 0: write the screen
waits on 1, accepted, result: green on white
has part 5, requested, what: draw one row
```

**`CLI-next`.** `next` MUST print one line for each ready task, in the order of `TASK-order`,
as `N STATE DOER: TEXT`. With `--doer WHO` it MUST print only that doer's tasks. It MUST print
20 lines at most, or, with `--limit N`, N lines at most, where N is digits only, from 1 to
1,000. It MUST
end with exit status 0 when no task is ready, as when one is.

**`CLI-next-notes`.** When `next` has no line to print, it MUST print the note
`no task is ready`, or, with `--doer`, the note `no task is ready for WHO`. When more tasks are
ready than the limit, it MUST print the note
`K more tasks are ready; --limit T shows them all`, where K is the count left out and T is the
count of every ready task, or with `--doer` of that doer's ready tasks. When T is over 1,000,
the note MUST be `K more tasks are ready; the largest --limit is 1000`.

*Informative.* An example of `next`:

```text
1 requested haiku: pick the colours
0 promised person: write the screen
```

**`CLI-usage`.** `usage` MUST print these lines, in this order, and no others.

1. One line for each key that spent anything this month, by name, in the order of the names:
   `KEY today: TODAY, this week: WEEK, this month: MONTH`. The day and the week start at
   midnight, UTC, and the week starts on Monday.
2. One line for each character that spent anything this month, by name:
   `character NAME this month: MONTH`.
3. One line for each task that made a model request, by number: `card N: COST, COUNT requests`,
   where `COST` counts the requests of the tasks part of it.
4. When no model request reached persistence this month, the one line `nothing was spent`.

A cost is `$` and four decimal places below a dollar, and two at a dollar or more. A cost starts
with `about ` when part of the total came from a list price, and ends with `, COUNT with no price` when some
requests have no price. `usage` MUST NOT add an entry.

*Informative.* An example of `usage`:

```text
openrouter today: $0.0042, this week: $0.0315, this month: $0.1280
character helper this month: $0.1280
card 3: $0.0029, 7 requests
```

### 2.5 Errors

**`CLI-exit-status`.** The cli MUST end every run with one of four exit statuses.

| exit status | when | what a session does next (informative) |
|---|---|---|
| 0 | The run did what the command line asked. | Goes on. |
| 1 | The tasks' rules refused the change, at step 9 of `CLI-order`. | Changes the command. The same command fails again. |
| 2 | The cli could not read the command line, at steps 3 to 7 of `CLI-order`. | Corrects the command line, with the help. |
| 3 | Persistence failed, at step 8 of `CLI-order` or while adding the entry. | Leaves the command unchanged, and tells the person. |

**`CLI-error-message`.** An error message MUST be one line that says what the error is and
then the next step. It MUST quote the argument at fault, and MUST name the task and its state
where there is one. A quoted argument MUST stand in double quotes on one line, with a
backslash before each double quote and each backslash inside, and with no control character
printed as itself. It MUST NOT print the inner form of an error from the cli's own code.

**`CLI-error-wording`.** After `thread-flow-cli: `, an error message MUST have the wording this
table gives for its error, with the run's own values in place of the example's: the quoted
argument, the option, the subcommand, the numbers, the names, the states, the moves, `PATH`,
and `REASON`. `REASON` is the operating system's or persistence's own message. For entries that
do not build a graph, `REASON` MUST be the error message that this doc gives the same refused
change, up to its first semicolon. An entry's number MUST be its place in persistence, counted
from 0.

| exit status | the error | the error message, with one run's values |
|---|---|---|
| 2 | an unknown option | `"--jsn" is not an option; the options are --store, --as, --doer, --when, --limit, --help and --version; put -- before a text that starts with a dash` |
| 2 | an option given twice | `--doer is given twice` |
| 2 | an option with no value | `--doer needs a value: --doer WHO` |
| 2 | no subcommand | `no subcommand given; run thread-flow-cli --help` |
| 2 | an unknown subcommand | `"promse" is not a subcommand; the subcommands are add, link, promise, decline, release, withdraw, accept, reject, counter, done, show, next, usage and help` |
| 2 | an option the subcommand does not use | `--when goes with add, not with next` |
| 2 | a missing operand | `promise needs a task number: promise N` |
| 2 | an operand too many | `"the" is one operand too many for add; put a text of two or more words in quotes` |
| 2 | a number that is not digits | `"two" is not a task number; a task number is digits only, such as 3` |
| 2 | a number that is too large | `"99999999999999999999" is over the largest task number` |
| 2 | an empty text | `the text is empty` |
| 2 | a text that is too long | `the text is 1204 bytes, and the largest is 1000` |
| 2 | a control character in a text | `the text holds a control character` |
| 2 | an argument that is not UTF-8 | `an argument is not UTF-8` |
| 2 | a bad `--when` | `--when takes check, larger-task or person, not "soon"` |
| 2 | a bad `--limit` | `--limit takes a number from 1 to 1000, not "0"` |
| 2 | a bad `--doer` | `--doer takes person or a name with no white space, not ""` |
| 2 | a bad kind of link | `the kind of link is part-of or waits-on, not "blocks"` |
| 2 | no persistence | `no persistence given; give --store PATH or set THREAD_FLOW_STORE` |
| 2 | no caller | `no caller given; give --as WHO or set THREAD_FLOW_AS` |
| 2 | a bad name for the caller | `--as takes person or a name with no white space, not "my character"` |
| 2 | standard input that is not UTF-8 | `standard input is not UTF-8` |
| 2 | standard input that fails on a read | `standard input could not be read: REASON` |
| 3 | persistence that does not open | `persistence at PATH did not open: REASON; tell the person` |
| 3 | persistence that fails on a read or a write | `persistence failed: REASON; tell the person` |
| 3 | entries that do not build a graph | `entry 12 of persistence does not apply: REASON; no run can work until someone repairs persistence; tell the person` |
| 1 | no such task | `there is no task 9; the tasks are 0 to 8` |
| 1 | no such task, in persistence with none | `there is no task 9; persistence has no task yet, and add WHAT makes the first` |
| 1 | a doer's move from another caller | `task 1 is haiku's to promise, and this run is as person; next --doer person lists the tasks that are yours` |
| 1 | a move that does not apply | `task 1 is promised, so promise does not apply; from promised the doer may done or release, and the requester may withdraw` |
| 1 | a move on a task that has ended | `task 1 is accepted, and no move applies to a task that has ended` |
| 1 | a link from a task to itself | `task 2 cannot wait on itself`; `task 2 cannot be part of itself` |
| 1 | a link the graph already has | `task 2 already waits-on task 1` |
| 1 | a second larger task | `task 2 is already part of task 0, and a task is part of one larger task` |
| 1 | a link that would close a cycle | `task 1 waits-on 2 would close a cycle` |

**`CLI-error-variants`.** Where one error of `CLI-error-wording` has more than one form, the
error message MUST have the wording this table gives.

| the error | the error messages |
|---|---|
| an option the subcommand does not use | `--doer goes with add and next, not with promise`; `--when goes with add, not with next`; `--limit goes with next, not with add` |
| a missing operand of `add` | `add needs a text: add WHAT` |
| a missing operand of `link`, by the first one missing | `link needs a task number: link N part-of M`; `link needs a kind of link: link N part-of M`; `link needs a second task number: link N part-of M` |
| a missing operand of `promise`, `decline`, `release`, `withdraw`, `accept`, `reject`, or `show` | `promise needs a task number: promise N`, with the subcommand's own name |
| a missing operand of `counter`, by the first one missing | `counter needs a task number: counter N WHAT`; `counter needs a text: counter N WHAT` |
| a missing operand of `done`, by the first one missing | `done needs a task number: done N RESULT`; `done needs a result: done N RESULT` |
| a link the graph already has | `task 2 already waits-on task 1`; `task 2 already part-of task 0` |
| a link that would close a cycle | `task 1 waits-on 2 would close a cycle`; `task 1 part-of 2 would close a cycle` |
| a stored plain move that is a counter | `task 3 cannot take a counter as a plain move` |
| a stored plain move that is a report | `task 3 cannot take a report as a plain move` |
| a stored hand-over that `TASK-hand-over` does not allow | `task 3 is promised, so hand over does not apply; a task goes to another doer only while it is requested, declined, released or lapsed` |

*Informative.* No subcommand writes the changes of the last three rows. The cli meets them
only in persistence that another component wrote.

**`CLI-moves-named`.** When a move does not apply to a task's state, the error message MUST
name every move that `TASK-moves` allows from that state, the doer's and the requester's, and
MUST leave out a side that has no move from that state. The four sentences MUST be these.

- `from requested the doer may promise, decline or counter, and the requester may withdraw`
- `from countered the requester may accept or withdraw`
- `from promised the doer may done or release, and the requester may withdraw`
- `from reported-done the requester may accept or reject`

**`CLI-who`.** The cli MUST refuse a doer's move from any caller but the task's doer, with
exit status 1. The doer's moves are `promise`, `decline`, `counter`, `done`, and `release`. The
caller `person` matches the doer `person`, and a character's name matches a doer of the same
name, byte for byte. The requester's moves are `accept`, `reject`, and `withdraw`, and the
cli MUST allow each of them from any caller.

### 2.6 Keeping the contract

**`CLI-contract`.** From thread-flow's first release, whoever changes the cli MUST keep
every subcommand, option, state name, exit status, and line of `show` and `next` that this doc
gives. Before that release, whoever changes one of them MUST change this doc in the same
commit.

*Informative.* A later version can add to them.

## 3. What is not protected

This doc makes no security claim, so it names no attacker.

**What the cli's checks do protect.** They protect persistence from a mistaken command by a
session that gives its own name truthfully. Such a session cannot add an entry that the tasks'
rules refuse, and under `CLI-who` cannot make a doer's move on another doer's task.

**What they do not protect.**

- **The caller's name is the caller's own word.** `--as` takes any name, with no proof. A
  session that gives another's name passes `CLI-who`. `CLI-who` compares two names, and
  cannot tell who typed one.
- **A requester's moves.** The cli shows a task's requester, and holds no move to it.
  Any caller may accept, reject, or withdraw.
- **An character stored under the name `person`.** No command line can add one. In persistence that
  another component wrote, `CLI-who` takes such a character for the person, since it compares
  names.
- **Two runs at the same moment.** That gap belongs to every component of thread-flow, and
  the [domain specification](01-domain.md), section 3, describes it.

## 4. Tests

**`CLI-tests-cover`.** The cli's tests MUST cover every id of section 2 but
`CLI-contract`, which binds whoever changes the cli and has no test. They MUST cover each row of the
table in `CLI-entry`, and each row of the table in `CLI-error-wording`. Each test's name or its
doc comment MUST hold the id it covers.

**`CLI-tests-run-the-program`.** Each id of sections 2.2 to 2.5 MUST have a test that runs
the built cli as a session runs it. Each test that runs the cli MUST compare three
things with this doc:

1. the whole of what the cli prints to standard output;
2. the whole of what it prints to standard error;
3. its exit status.

A test that makes the writes to a stream fail MUST compare the other two. Where this doc
leaves a part of a line to the system, as with REASON, a test MUST compare the rest of that
line. Each test that runs the cli MUST make its own persistence file and remove it.

**`CLI-tests-mutation`.** The cli's code MUST pass the mutation test of
`TASK-tests-mutation`.

**`CLI-tried-by-hand`.** Before anyone calls a build done, a session MUST run every subcommand
by hand against temporary persistence, with the help as its only guide.
