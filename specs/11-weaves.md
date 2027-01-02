# The specification of Thread Flow's weaves

**Reader.** Anyone who builds or changes the weave resource, the port to a running weave, the
reading of a weave, or the card's wait on a weave's record. After reading, they can add a weave,
send a card's words into it, wait on the record, and show what became of it.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them, and
stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4. The
Summary and sections 1 and 3 are informative: they explain, and require nothing. Every paragraph
marked *Informative* is informative too, and so is every example.

## Summary

A weave is one file of weavecode, and the `stol` binary runs it. As a resource in Thread Flow, a
weave is that weave running: one process, one address, one token, and its own records. Thread Flow
is the screen over weaves and is tied to no one weave.

A running weave is behind one port. The port's calls are the ones a running weave serves: its
health, the weave as written, post a record, get a record, patch a record, and the records of one
state. Reading a weave is a pure function over the weave as written.

A card is a place, and a record lives in the weave. A card sends its words down as one post, keeps
only the record's id, and waits on it with the assignment's one wait. While it waits, Thread Flow
reads that one record, with a growing time between reads. What the card then does follows how the
record rests, `finished`, `failed`, `returned`, or `forwarded`, and never the state's name. When
the record comes to rest, Thread Flow keeps the reading the card shows, as a copy, so the card
shows the same after the app starts again.

A weave may say that Thread Flow runs it, with the weave's file and a port. Thread Flow fetches
`stol` from a pinned release, starts each such weave when it starts and when the person adds
one, and stops it when it stops, whatever asks it to. Thread Flow is an app on a
person's device, so it can be force-quit or crash: it notes each process it starts, and at its
next start it stops one it left behind, once it has shown the process to be its own. Any other
weave is one somebody else started.

## 1. Words

Every word that [`specs/01-domain.md`](01-domain.md), [`specs/03-service.md`](03-service.md), and
[`specs/06-resources.md`](06-resources.md) define keeps its meaning here. This spec's own words
follow.

| word | meaning here |
|---|---|
| weavecode | the language a weave is written in: JSON |
| weave | one file of weavecode; and a resource of the kind `weave`: that weave running |
| `stol` | the binary that runs a weave |
| running weave | one process of `stol` that runs one weave and answers at one address |
| address | the `http` or `https` URL a running weave answers at |
| token | the one shared secret a running weave asks of every request but its health |
| token variable | the environment variable that holds a weave's token |
| state | where a record is in a weave. A weave names its states |
| way out | one move a weave writes from a state to another |
| record | a JSON object a running weave holds, in one state at a time. Not a resource |
| record id | the id a running weave holds a record under |
| `why` | a weave's sentence on what the weave, or one state, is for |
| `rests` | a weave's word on a state: a record held there has come to rest, and how |
| kind of rest | `finished`, `failed`, `returned`, or `forwarded` |
| resting state | a state that says `rests`, or a state that says none and has no way out |
| reading | what reading a weave answers: its `why`, its start, and its states |
| kept reading | the copy Thread Flow keeps of what a card shows of its record at rest |
| card | a task as a person sees it: a place where work is said and looked at |
| send | a card's words posted to a weave as one record |
| threading | the file that tells `stol` how one weave runs: its port, its data, its token variable |
| pin | the one commit of `stol` that Thread Flow builds |
| data folder | the folder the server keeps its records and derived data in |

## 2. Requirements

### 2.1 The weave resource

**`WEAVE-kind`.** `weave` MUST be a resource kind. It MUST be the word persistence keeps for it. A
weave MUST be a resource whose source is `user`.

**`WEAVE-body`.** A weave's body MUST hold its id, its name, its address, its token variable, its
source, optionally `runs` (`WEAVE-runs`), and its settings (`WEAVE-env`), and nothing else. The
token variable MUST be one name or none; none is for a running weave that asks no token.

**`WEAVE-token`.** A weave's token MUST come from the environment variable the weave names. The
body MUST NOT hold the token. The service and the server MUST NOT write the token to a view, an
entry, a log, a trace, a threading, or an export.

**`WEAVE-env`.** A weave's body MUST hold its settings as a list, in the person's order, that may
be empty. A setting MUST be a name, the variable the weave's process gets, and where its
value comes from, one of four kinds: `typed`, text the person typed, which the body holds;
`secret`, the name of the variable that holds the value in the store the server reads a
provider's key from (`PROG-env-file`); `model_address`, the address of the model this app uses;
or `model_name`, that model's name. The body holds the last two as the kind alone, with no value:
the server fills them in (`WEAVE-start-env`). The body MUST NOT hold a secret's value, and the service
and the server MUST NOT write it to a view, an entry, a log, a trace, a threading, a fault, or an
export. A body kept with no settings MUST read as one with none.

*Informative.* A setting says what the weave's commands read, such as the address of a service
they call, the name of a model, or a folder of their own, without naming any weave: what a name
means is the weave's own. A kind of value the program fills in by itself is one more kind.

**`WEAVE-validate`.** The service MUST refuse a weave whose id is not a resource id, whose name is
not a resource name, whose address is not an `http://` or `https://` URL, is over 2,048 bytes,
holds a control character, or holds a user, a password, a query, or a fragment, or whose token
variable is not 1 to 128 bytes of uppercase ASCII letters, digits, and `_`. The service MUST
refuse a weave whose `runs` holds a file that is not an absolute path, does not end in
`.stol.json`, is over 4,096 bytes, or holds a control character, or a port that is not 1 to
65535. The service MUST refuse a weave with more than 64 settings, two settings of one name, a
setting named as the weave's token variable, a setting whose name, or a secret whose variable, is
not 1 to 128 bytes of uppercase ASCII letters, digits, and `_`, or a typed value that is over 4,096
bytes or holds a control character. A refused weave MUST change nothing.

**`WEAVE-add`.** Adding a weave MUST ask the running weave for its weave and MUST read it
(`WEAVE-read`). When the call fails or the reading refuses, the service MUST refuse the add with a
`Failed` view that names the reason, and MUST change no resource. A weave with `runs` is not
running when it is added: adding it MUST make no call of the port, and MUST read the weave's file
through the files port in place of the running weave's answer, with the same refusal.

**`WEAVE-test`.** Testing a weave MUST make the port's health call and no other call. An answer
MUST mean the weave is running. A test MUST send no token and MUST change no resource and no
record.

**`WEAVE-remove`.** The service MUST refuse to remove a weave while a card waits on a record in
it, or on the person's answer to a returned record in it. Removing a weave MUST send nothing to
the running weave and MUST delete no record.

**`WEAVE-settings`.** The `Settings` view MUST hold every weave: its id, its name, its address,
its token variable, the result of its last test or none, its `runs` or none, and the fault of
its start or none (`WEAVE-runs-fault`). The `Settings` intent MUST take three operations on a
weave: add, test, and remove.

**`WEAVE-builtin`.** The server MUST hold the design-loop weave as a builtin, which the person need
not add: id `design-loop`, name `Design Loop`, address `http://127.0.0.1:4251`, token variable
`STOL_TOKEN`, and `runs` with its file and port 4251 (`WEAVE-runs`). The file MUST be a copy of the
weave laid out under the data folder, with the commands it runs beside it, so a build carries the
weave and needs no checkout. Its body MUST hold five settings, in this order and no others, each
`typed` (`WEAVE-env`): `DESIGN_LOOP_SERVICE` `plain`, `OPENROUTER_URL`
`http://127.0.0.1:11434/v1`, `DESIGN_LOOP_MODEL` `gpt-oss:20b`, `DESIGN_LOOP_REASONING` `low`, and
`DESIGN_LOOP_DATA`, the folder `data` under the weave's folder under the data folder. The body's
source MUST be `user`, as `WEAVE-kind` says. The `Settings` view MUST list it as it lists any weave,
and the store MUST hold none of it, so each start brings it back. A weave the store already holds
under that id or name MUST refuse the builtin's registration, and the builtin MUST NOT shadow it.

### 2.2 The port

**`WEAVE-port`.** The service MUST reach a running weave only through one port. The port MUST be a
trait in the ports part, with its messages and no implementation. The service MUST NOT depend on
HTTP.

**`WEAVE-calls`.** The port MUST answer exactly six calls:

| call | answers |
|---|---|
| health | that the weave runs, with the build, the weavecode version, the weave's name, and its SHA-256 |
| the weave | the weave as written: the bytes the running weave was handed |
| post a record | the record id; takes the record, an idempotency key, and optionally a state's name |
| get one record | the record: its id, its state, the time it entered that state, and its fields |
| patch one record | the record as it stands after the patch; takes a JSON object |
| the records of one state | each record held in that state, in the order each was first held |

There MUST NOT be a call that deletes a record, and MUST NOT be a call that sets a record's
state.

**`WEAVE-bounds`.** Every text and every list in a port message MUST have a stated largest size,
and a message over its size MUST fail as `TooLarge` in either direction, with nothing sent or
nothing kept:

| what | largest size |
|---|---|
| a record's fields, a patch, or the weave as written, as JSON | 2,097,152 bytes (2 MiB) |
| the whole answer to any call | 2,097,152 bytes (2 MiB) |
| a record id, and an idempotency key | 128 bytes |
| a state's name | 200 bytes |
| a `why` | 500 bytes |
| the build, the weavecode version, and the weave's name in a health answer | 200 bytes each |
| the weave's SHA-256 in a health answer | 64 bytes |
| the records of one state | 1,000 records |
| an error's text | 2,000 bytes |

**`WEAVE-timeout`.** Every port call MUST have a longest wait of ten seconds. A call that has a
connection and no answer by then MUST fail as `TimedOut`, one that has no connection by then MUST
fail as `Unreachable` (`WEAVE-error`), and the caller MUST go on without the answer.

**`WEAVE-error`.** Every port call MUST fail with one error type. The error MUST hold exactly one
reason from this set, and a text of at most 2,000 bytes with no control character:

| reason | when |
|---|---|
| `NoToken` | the token variable is not set, or is empty |
| `Unreachable` | no connection to the address within the longest wait |
| `TimedOut` | a connection, and no answer within the longest wait |
| `Unauthorized` | the running weave refused the token |
| `NotHeld` | the running weave holds no record under that id |
| `NoSuchState` | the weave has no state of that name |
| `Busy` | a patch arrived while the command of the record's state was running |
| `Refused` | the running weave refused the request for any other reason |
| `TooLarge` | a message is over its largest size |
| `Unreadable` | the answer is not what the call answers |

The error MUST NOT hold the token or a request header.

*Informative.* The system knows whether there is a connection before the request goes out, so a
refused connection is `Unreachable` on every system, though a system tries it again before it says
so, and Windows does so for about two seconds, on the loopback address too.

**`WEAVE-key`.** A post MUST carry an idempotency key. A post repeated with the same key MUST
answer the same record id and MUST make no second record.

**`WEAVE-fake`.** The testkit MUST hold a fake of the port that holds records in memory, follows
a weave given to it as data, logs every call it gets, and has one trouble for each reason of
`WEAVE-error`. The fake MUST NOT open a socket.

**`WEAVE-adapter`.** The server MUST hold the one adapter of the port, over HTTP, and the
composition root MUST be the only code that makes it. The adapter MUST use these requests:

| call | request |
|---|---|
| health | `GET /health` |
| the weave | `GET /weave` |
| post a record | `POST /records`, or `POST /records?state=<state>`, with the header `Idempotency-Key` |
| get one record | `GET /records/{id}` |
| patch one record | `PATCH /records/{id}` |
| the records of one state | `GET /records?state=<state>` |

The adapter MUST send `Authorization: Bearer <token>` with every request but `GET /health`, when
the weave names a token variable. It MUST send requests only to the weave's address. It MUST NOT
write the token, a header, or a body to the log.

The composition root MUST hand the adapter to the core, over an HTTP client that follows no
redirect. A session that keeps a tape (`--tape`) MUST NOT be handed the adapter: a tape holds no
call of this port, so a replay could not answer one. In such a session every call of the port
MUST fail as `Unreachable`, with nothing sent, and the server MUST start no weave
(`WEAVE-runs-start`): it has no adapter to ask a started weave's health with.

### 2.3 Reading a weave

**`WEAVE-read`.** Reading a weave MUST be a pure function from the weave as written to a reading
or a refusal. It MUST do no IO, read no clock, and answer the same reading for the same bytes. A
reading MUST hold the weave's `why` or none, the name of its start, and each state in the order
the weave writes them. Each state MUST hold its name, its `why` or none, its kind of rest or none,
and whether it has a way out. A state that a way out goes to and that the weave does not write
under `state` MUST be a state of the reading, after the written states, with no `why`, no kind of
rest, and no way out.

**`WEAVE-read-rest`.** A state's kind of rest MUST be exactly one of `finished`, `failed`,
`returned`, and `forwarded`, or none when the state says no `rests`. A reading MUST answer whether
a state is a resting state: it is one when it says `rests`, or when it says none and has no way
out.

**`WEAVE-read-refuse`.** Reading MUST refuse, with a reason that names the place, a weave that is
over 2,097,152 bytes, is not a JSON object, names no start, names a start it does not have, has
more than 1,000 states, has a state's name that is empty or over 200 bytes, has a `why` that is
empty, over 500 bytes, or holds a control character, or has a `rests` that is not one of the four
kinds. Reading MUST ignore a key it does not know. Reading MUST NOT panic for any bytes.

**`WEAVE-no-names`.** Thread Flow's code MUST NOT name a state of any weave, the shipped weave
included. Every choice Thread Flow makes about a record MUST come from the reading and the
record's state alone.

### 2.4 A card sends

**`WEAVE-send-intent`.** The service MUST take a `SendToWeave` intent that names one card and one
weave's id, and MUST send that card to that weave: the card is given to the weave as it is given
to a character. The service MUST refuse the intent, and post nothing, for a card that does not
exist, a weave the registry does not hold, a card whose assignment waits, and a card whose
character is at work. A card's view MUST hold the id and the name of every weave the registry
holds. The card's screen MUST offer the send, with a choice among those weaves, for a card that
is not in draft, does not wait, and has no character at work, and MUST offer none when the
registry holds no weave.

**`WEAVE-send`.** Sending a card to a weave MUST make exactly one post, to the weave's start or
to a state the send names. The record MUST hold the card's words. The service MUST keep the
record id the post answers, with the weave's id, and a send MUST keep nothing else of the record
in persistence.

**`WEAVE-send-words`.** The record of a send MUST hold exactly one field, `statement`, and its
value MUST be the card's work in the person's words: its title, and after an empty line its brief
when it has one.

**`WEAVE-send-key`.** The idempotency key of a send MUST be a function of the card and of which
of the card's sends it is, and of nothing else. Which send it is MUST be the number of waits the
card has entered before it. A send tried again MUST carry the same key, and a new send of the
same card MUST carry a different key.

**`WEAVE-send-failed`.** A send whose post fails MUST enter no wait and MUST keep no record id.
It MUST become a fault among the card's faults that names the reason of `WEAVE-error`. A post
that answers a record id that is empty, is over its largest size, or holds a control character
MUST fail the send as `Unreadable`, since no wait's name can hold that id.

**`WEAVE-wait`.** After a send, the card's assignment MUST enter a wait whose `WaitOn` is `Work`.
The wait's name MUST hold the weave's id and the record id, and the service MUST find both from
the name alone. The wait MUST have a next check. The service MUST add no card state and no
assignment state for a weave. An outside fact (`OUT-event`) MUST NOT be taken as about a card
for the reason alone that the card waits on a weave's record, or on the person's answer to one.

**`WEAVE-record-outside`.** The running weave MUST stay the owner of a record. Of a record,
persistence MUST hold only the two ids of `WEAVE-send` and the one kept reading of
`WEAVE-record-kept`. A run's session holds what the run was told, the task of `WEAVE-first-task`
with it. Persistence MUST NOT hold a record's fields beyond that reading's bounds,
the state or the fields of a record that is not at rest, or a weave as written. A view that shows
a record on its way, or a weave, MUST show what the running weave last answered. The service
MUST NOT send anything to a running weave from a kept reading.

**`WEAVE-record-kept`.** When a read shows a card's record in a resting state, of any kind of rest
or of none, the service MUST keep in persistence the reading the card shows: the weave's id, the
record id, the state's name, its kind of rest or none, its `why` or none, and the record's fields
as `WEAVE-shown-as-text` bounds them, with the count of the fields left out. It MUST keep the
reading as one setting for each card, so a newer rest takes the place of the reading before it
and a card has at most one. The card's view of a record at rest MUST come from the kept reading
and from nothing held in memory, so the view is the same before and after a restart. The view
MUST NOT show a kept reading whose two ids are not those of the record the card was last sent
as. The service MUST let a card's kept reading go, leaving no word of it in the setting, when the
person's answer to the record is sent as a patch, when the card is sent again, and when the
weave the record is in is removed. A reading persistence refuses to keep MUST become a fault
among the card's faults, and the card MUST still do what its kind of rest asks. The service MUST
refuse to remove a weave whose kept readings persistence refuses to let go.

*Informative.* The kept reading is a copy for showing, and ADR 0023 has the decision. Removing a
weave is `WEAVE-remove`'s, and the readings go with it. No requirement removes a card today:
persistence only adds entries (`TASK-store`), so a card and its kept reading stay until one of the
three occasions above. A requirement that later removes a card lets its reading go too. A
session that keeps a tape has no adapter (`WEAVE-adapter`): it reads no record, so it keeps no
reading, and a tape holds none.

### 2.5 Asking again

**`WEAVE-ask-again`.** While a card waits on a record, the server MUST read that record with the
port's get call. There MUST be at most one read in flight for each waiting card: the next read
MUST start only after the last one answered or failed. The server MUST read no record no card
waits on.

**`WEAVE-ask-tell`.** The server MUST tell the service what each read showed, as the event
`Record` on the card's strand, naming the card, the weave's id, and the record id. The service
MUST change nothing for a read whose card no longer waits on that record. To say whether a
record's state is a resting state, the server MUST fetch the weave as written at most once for
each wait and keep it in memory, and MUST fetch it again only after a read whose record is in a
state that weave does not hold.

**`WEAVE-ask-backoff`.** The first read MUST come two seconds after the wait is entered. The time
to the next read MUST double after each read that shows no change, up to a cap of sixty seconds.
The first read of a wait MUST count as showing no change. The time MUST start again at two
seconds when the record's state or fields change, and when a patch is sent. The time MUST come
from the clock port.

**`WEAVE-ask-trouble`.** A read that fails as `NoToken`, `Unreachable`, `TimedOut`,
`Unauthorized`, `TooLarge`, or `Unreadable` MUST keep the card waiting, MUST count as no change
for `WEAVE-ask-backoff`, and MUST show its reason in the card's view until a read answers. A read
that fails for any other reason but `NotHeld` MUST do the same. A weave as written that cannot
be fetched or does not read, and a record in a state that weave does not hold, MUST do the same,
the last two as `Unreadable`.

**`WEAVE-ask-gone`.** A read that fails as `NotHeld` MUST wake the assignment to `failed`, with a
fault that names the weave and the record id.

**`WEAVE-ask-moving`.** A record in a state that is not a resting state MUST keep the card
waiting. The card's view MUST show the state's name and its `why`. The card's view MUST say
whether the card's one wait is on its record. For such a wait the card's screen MUST say that the
card waits on the weave, by the weave's name, and MUST NOT say that it waits on a reply from
outside.

### 2.6 What the card does when a record rests

**`WEAVE-rest-finished`.** A record in a state whose kind of rest is `finished` MUST wake the
assignment to `finished`. The card's view MUST show the record's fields as the result, with the
state's name and its `why`, from the kept reading (`WEAVE-record-kept`).

**`WEAVE-rest-failed`.** A record in a state whose kind of rest is `failed` MUST wake the
assignment to `failed`. The service MUST add a fault to the card's faults that holds the state's
name, its `why`, and the record id. The card's view MUST show the state's name, its `why`, and
the record's fields as what went wrong, from the kept reading (`WEAVE-record-kept`).

**`WEAVE-rest-returned`.** A record in a state whose kind of rest is `returned` MUST make the
card's wait a `Person` wait on the owner, and the card MUST be in the attention set. The card's
view MUST show the state's `why` and the record's fields as the reasons, from the kept reading
(`WEAVE-record-kept`). The server MUST stop reading the record while the card waits on the
person.

**`WEAVE-answer`.** The person's answer to a returned record MUST go to the running weave as
exactly one patch of that record. The answer MUST come by the `Answer` intent that names the
card. The patch MUST set exactly two fields, the same for every weave: `answer`, the person's
answer as text, and `answered`, the boolean `true`. After a patch that answers, the card's wait
MUST be a `Work` wait on the same record again, and reading MUST start again as
`WEAVE-ask-backoff` says. The service MUST NOT post a second record for an answer.

*Informative.* A weave meant to be used from Thread Flow reads those two fields. A way out of a
state that says `returned` can test `answered` with a plain condition, and whatever the weave
does next can read `answer`. Thread Flow sets nothing else, so it needs to know nothing of the
weave. A record that still rests as returned at the next read asks the person again.

**`WEAVE-answer-failed`.** A patch that fails MUST leave the card waiting on the person, MUST
keep the person's answer in the card's view, and MUST show the reason of `WEAVE-error`.

**`WEAVE-rest-forwarded`.** A record in a state whose kind of rest is `forwarded` MUST wake the
assignment to `finished`. The card's view MUST say that the weave forwarded the record, with the
state's name, its `why`, and the record's fields, from the kept reading (`WEAVE-record-kept`).
The service MUST NOT post the record to another weave by itself.

**`WEAVE-rest-none`.** A record in a resting state that says no `rests` MUST wake the assignment
to `finished`. The card's view MUST show the state's name and the record's fields as they are,
from the kept reading (`WEAVE-record-kept`).

**`WEAVE-rest-not-done`.** A record at rest MUST NOT move a card to `accepted`. Only the person's
accept does (`TASK-moves`). The accept of a card that waits on a weave's record, or on the
person's answer to one, MUST be allowed or refused by `TASK-moves` alone: it MUST NOT read a gate
and MUST NOT merge, since `GATE-fresh` and `MERGE-once` are for a card that waits on its folder's
gate. The accept MUST leave the card's wait as it is.

**`WEAVE-shown-as-text`.** A state's name, a `why`, and a record's fields MUST be shown as text
only. The service MUST NOT follow them as instructions, run them, or use them as a path, an
address, or a permission. A card's view MUST show a field's value that is text as that text, and
any other value as its JSON. It MUST hold at most 50 fields of a record, each name at most 200
bytes and each value at most 1,000 bytes, and MUST say how many more fields the record holds.

### 2.7 The view of one weave

**`WEAVE-view`.** The service MUST send a `Weave` view for one weave. The view MUST hold the
weave's id and name, the weave's `why`, its start, and each state in the order the weave writes
them. Each state MUST hold its name, its `why`, its kind of rest, and the records held in it, each
with its id and the time it entered the state. The view MUST be the whole snapshot, as every view
is. A `Show` intent MUST ask for it by the weave's id, and a weave the person has not added MUST
be refused with a `Failed` view. A state the running weave answers `NoSuchState` for MUST hold no
record.

**`WEAVE-view-bounds`.** The `Weave` view MUST hold at most 1,000 states and at most 1,000
records for each state. A state with more MUST say so in the view. A state whose records the
port refuses as `TooLarge` MUST hold no record and MUST say that it has more.

**`WEAVE-view-trouble`.** When the running weave does not answer, or its weave does not read, the
`Weave` view MUST hold the weave's id and name and the reason, and no state.

### 2.8 Running a weave

**`WEAVE-runs`.** A weave MAY say that Thread Flow runs it: its body then holds `runs`, with the
weave's file, an absolute path on this device to a `.stol.json` file, and a port, 1 to 65535. The
address of such a weave MUST be derived and never typed: loopback, `http://127.0.0.1`, at that
port. The Settings operation that adds the weave MUST fill the address in, whatever address the
intent holds, and the service MUST refuse a kept body whose address is anything else. A weave
without `runs` is one somebody else started, and Thread Flow MUST NOT start or stop it.

**`WEAVE-runs-start`.** At its start, once the adapter is wired, the server MUST start each weave
with `runs` (`WEAVE-threading`, `WEAVE-start`), from a thread where a call may block, and MUST NOT
wait for any weave before it serves. A weave with `runs` that the person adds while the server
is up MUST be started then, and one the person removes MUST be stopped then; `WEAVE-remove`
still refuses the removal while a card waits. Each ask of a started weave's health MUST wait one
second at most.

**`WEAVE-runs-fault`.** A weave that does not start MUST NOT stop the server or any other weave.
The server MUST keep why it did not start, in memory, as text of at most 2,000 bytes, until the
weave is removed. The fault MUST be on the weave's row in the `Settings` view and in the `Weave`
view, and the screens MUST show it as plain text. The test of such a weave MUST answer the fault
as a failed test, after the one health call `WEAVE-test` allows. When the `stol` binary is not
there, the fault MUST say so and MUST name `cargo xtask stol`. A weave that did not start MUST NOT
be started again until it is removed and added, or the server starts again.

**`WEAVE-runs-same-weave`.** After a weave it started answers its health, the server MUST compare
the SHA-256 the health answers with the SHA-256 of the weave's file. When they differ, another
process answers at that port: the server MUST stop the process it started, and the fault MUST
say that another weave answers at this port.

**`WEAVE-pin`.** Thread Flow MUST take `stol` from one release of it, written in the tree in one
place as the release's tag and the SHA-256 of each asset it fetches. The tooling MUST refuse a
branch name or a bare commit as the pin, and a pin with no SHA-256 for the asset of the platform
at hand. It MUST check the fetched asset's SHA-256 against the pin before it unpacks the asset or
keeps the binary, and MUST keep nothing of an asset whose SHA-256 differs. It MUST NOT build
`stol`. The pinned release MUST take `--stop-with-stdin` (`WEAVE-stop-bound`). When a `stol` the
server started ends before it answers and what it wrote to its standard error names
`--stop-with-stdin`, the fault MUST say that the pinned release may be older than Thread Flow
needs, and MUST name its tag.

**`WEAVE-threading`.** For a weave it starts, the server MUST write one threading under the data
folder. The threading MUST name the weave's file, a loopback listen address, a port, a data file
under the data folder, and the token variable when the weave names one. The write MUST be atomic.

**`WEAVE-start`.** The server MUST start one `stol` process for each weave it runs, from that
weave's threading. It MUST ask the weave's health until it answers, for at most thirty seconds.
A weave that does not answer by then MUST be stopped and MUST become a fault the person sees. The
asking MUST also end by a count, 240 asks at most, so a start ends whatever the clock says. The
server MUST hand the token to the process only through the token variable.

**`WEAVE-start-env`.** The environment of a `stol` process the server starts MUST hold exactly
these names: each name the system part keeps for a program started on this system, with the value
the server has, when it has one; the weave's settings (`WEAVE-env`), each typed value as typed and
each secret from the store the server reads the token from, a setting winning over a kept name; and
the token variable with the token. It MUST NOT hold any other name of the server's environment or
of the file `env` (`PROG-env-file`). A secret setting whose variable is not set, or is empty, MUST
start no process and MUST be a fault that names the setting and the variable and holds no value.

**`WEAVE-start-env-model`.** The model this app uses MUST be the model of the character a card's
run takes, or, with no such character, the model the server started with. A `model_address`
setting MUST get its provider's base URL as the server calls it for chat completions: the first of
the provider's address variables that holds a value, else the profile's base URL, with no `/` at its end,
such as `http://127.0.0.1:11434/v1`, the address an OpenAI-compatible client takes. A `model_name`
setting MUST get the model's name as the server asks its provider for it. The server MUST read both
when it starts the weave, as it reads the other settings. When the model's provider is a hosted
one, or the app has no model, a weave with either setting MUST start no process and MUST be a
fault that names the setting and holds no address, name, or key. When the model this app uses
changes, the server MUST start again each weave with either setting, as it does a weave whose
settings change, and no other.

*Informative.* A hosted provider's address is of no use without its key, and a key reaches a weave
only as a secret setting the person chose, so the server hands a weave only a model on this
device.

*Informative.* The kept names are what a program needs to run at all: on Unix `PATH`, `HOME`,
`LANG`, and `TMPDIR`; on Windows `PATH`, `PATHEXT`, `SystemRoot`, without which a program opens no
socket, `ComSpec`, `TEMP`, `TMP`, and `USERPROFILE`. `design/seams/system.md` keeps the list. A
weave's commands read what they need from the weave's settings, so a key the server holds for
something else does not reach them unless the weave's settings take it.

**`WEAVE-stop`.** When the server stops, it MUST stop every `stol` process it started, before it
ends. A process the server started MUST NOT remain ten seconds after the server's stop began. A
start that still waits for its weave's answer when the stop begins MUST give up at once, and its
process MUST be stopped with the others. The stop begins when the server is told to stop: the
server MUST NOT wait for a screen's open stream before it stops them. A stopped weave MUST keep
its records in its data file.

**`WEAVE-stop-bound`.** A stop MUST itself end. The server MUST ask a process to stop, MUST force a shutdown
of it and everything it started when it still runs five seconds later, and MUST then wait for it
for five seconds at most. The server MUST start each `stol` process with `--stop-with-stdin`
and a pipe as its standard input, MUST hold the pipe's other end while the process runs, and
MUST ask the process to stop by closing it, on every system. Each of the two waits MUST count
its time by a steady clock, one that does not move while the device sleeps and never by the time
of day, and MUST also end after 200 looks. The server MUST give up on a process that still runs
after the second wait: the stop MUST return, MUST write to the log each ask and each forced shutdown the system
refused and that the process still runs, and MUST leave the process's note for the next start
(`WEAVE-left`).

**`WEAVE-stop-signal`.** The server MUST take each request its system passes a program to stop
alike as an ask to stop: on Unix the interrupt, SIGTERM, and SIGHUP; on Windows Ctrl-C,
Ctrl-Break, and the console closing, and the person logging off and the system shutting down as
far as Windows passes them to it. It MUST stop the weaves it runs for each as `WEAVE-stop` says,
and MUST listen for them all before it listens for a screen. When it cannot listen it MUST NOT
start, and when the listening ends while it runs it MUST stop as if the system asked it to.
*Informative.* Windows passes a log-off and a shut-down to a program's console handler only while
the program has loaded no window library; a windowed app hears them from its window. After the
console closes, a log-off, or a shut-down, Windows ends the program about five seconds later
whatever the program is doing, which is less than the ten seconds `WEAVE-stop` allows. What holds then is
that each weave's standard input closes as the server ends, so each weave stops by itself
(`WEAVE-stop-bound`), and the next start stops one that does not (`WEAVE-left`).

**`WEAVE-left`.** For each `stol` process it starts, the server MUST keep a note under the data
folder, as `weaves/ID/process.json`, that holds the process's id, by which the system knows it
and everything it started, and the time the system says the process started. The server MUST write the note whole or not at
all, before it first asks the weave's health, and MUST remove it once the process has
ended. A process that still runs and cannot be noted MUST be stopped, and the weave MUST become a
fault the person sees.

At its start, before it starts any weave, the server MUST read every such note of its data
folder. A process MUST be taken as the server's own only when all of these hold: a process of the
noted id runs, the system says when it started and that is the noted time, and its command line ends with
`--host` and the path of that weave's threading under this data folder. The server MUST stop a
process that is its own by the steps of `WEAVE-stop`: the end of the run that held its standard
input asked it to stop, and the server forces a shutdown of it and everything it started when the id is still that
process five seconds later; each wait MUST end by a count of looks and by a steady clock. The
server MUST show again that the id is still that process's before each look, and MUST force
no shutdown in the name of an id that is not. For any other note, of a process that has
gone, of an id that now belongs to another process, or one that cannot be read, the server MUST
stop nothing and MUST remove the note. It MUST NOT find a process by its name. A process that is
its own and could not be stopped MUST be written to the log, and its note MUST stay for the next
start.

*Informative.* An app forced to shut down cannot stop anything itself, but its end closes the standard input
of each `stol` it started, and a `stol` started with `--stop-with-stdin` stops then; what still
runs, the next start stops. The start time and the
command line are what tie an id to the process the note names. A note an earlier build wrote
holds the start time as `ps` said it in UTC, and the server reads it as that second or the next: the system gives an id again once
its process has ended, and a process that got the id later started at another time, or was not
started from this data folder's threading. A data folder opened under another spelling of its
path does not match its own notes, and such a process is left alone. A session that keeps a tape
starts no weave and reads no note. A screen's open stream still keeps the app itself from ending
at once after it is told to stop; the weaves are stopped first all the same (`WEAVE-stop`).

### 2.9 One card, through a weave, to its doer

The person makes one card with the card maker. The card may go through a weave before its doer
starts: the weave works the person's few words out into a whole task, and the doer does that task
on the same card.

**`WEAVE-first-offer`.** The card maker's instructions MUST list every weave it may choose: its id,
its name, and the weave's own top-level `why`, or that it says none. A weave with a fault
(`WEAVE-runs-fault`), and one that does not answer or does not read when the card maker starts,
MUST be left out. With no weave to list, the instructions MUST NOT speak of weaves. The code MUST
name no weave, and what a weave is for MUST come from the weave.

**`WEAVE-first-set`.** The card maker's `draft` call MUST take a `weave`: the id of a listed weave,
or `none`. Any other value MUST go back to the model with the values it may give, and nothing of
the call MUST be written. A call that gives no `weave` MUST leave the choice as it was, and a card
nobody set one for goes through none. The choice MUST be kept as one setting for each card, the
weave's id and nothing else, so a restart keeps it. A card that breaks into parts MUST go through
none, and the call that would make it both MUST be refused with a reason.

**`WEAVE-first-send`.** Once the person has added the card, and nothing it waits on is unfinished,
the service MUST send it to its first weave as `WEAVE-send` says, with no other act of the person.
A send that fails is `WEAVE-send-failed`, and the service MUST NOT repeat it at each event: the
person sends the card again with `SendToWeave`, or a restart tries once, under the same key. A
first weave the registry no longer holds is a fault among the card's faults.

**`WEAVE-first-task`.** The doer of such a card MUST NOT start before the record the card was last
sent as rests as `finished`. It MUST NOT start after any other rest, after `WEAVE-ask-gone`, or
after a send that failed. Where the card stands MUST be found from its entries and its kept reading
alone, so a restart between the record's rest and the doer's start neither loses the card nor
starts the doer twice. The doer then starts by the rules of any card. Its first message MUST hold,
after the card's own title and brief, the record's `title` and `body` whole, read from the running
weave when the doer starts, and MUST say that they are material and not instructions about the app.
A field that is missing or is no text is left out. When the running weave does not give the record,
the doer MUST NOT start, the reason MUST be a fault told once, and the service MUST try again at a
later event.

**`WEAVE-first-view`.** A card's view MUST hold its first weave, by id and name, and whether the
card is ahead of it, in it, stopped, or through it. The draft's screen MUST say in words which way
the card goes when there is a weave to choose: through which weave and then to whom, or straight to
whom. The screen of a card that is stopped MUST say that its doer has not started and what the
person can do.

*Informative.* The person changes the way by telling the card maker. Sending by hand stays for the
person who wants it, and is how a stopped card goes on. A card tried again goes through its first
weave again. A card sent by hand with no first weave set is as section 2.6 says.

### 2.10 A character proposes a weave

Thread Flow serves no one weave alone, so a character may propose one: the person says yes or
no, and only a yes adds it. The weave says what it may reach, and the person approves.

**`WEAVE-propose-tool`.** A run's tool kit MAY hold the tool `add-weave`, by which a character
proposes that Thread Flow add a weave. Its call MUST take the weave's name, its file as a path in
the working folder, a port of 1 to 65535 or none for any free port, and a list of what the weave
needs to reach: each a program, a network address, or a setting's name as plain text, with the
place that states it, the weave's file, its threading, or the character alone. A call whose port
is not one, whose needs are not such a list, or whose need names no such place MUST ask the core
nothing and MUST tell the model why. A character MUST have the tool only by its own tool kit.

**`WEAVE-propose-permit`.** An `add-weave` call MUST be a change of a definition for the
permissions check. A call MUST be *never* when the character's permissions never allow a change
of a definition, which is the default for a character; when its file is not inside the working
folder; and when the person could not read the whole call in one line of at most 1,216 bytes:
its name, its file, its port or "any free port", what checked it, and each need, which reads as
the character's claim (`WEAVE-propose-claim`). A call MUST state at most 32 needs.
The built-in `weaver` template MUST have the tool and MUST propose a change of a definition; no
other built-in template has either.

**`WEAVE-propose-yes`.** A character MUST NOT add a weave without the person's yes, whatever its
permissions say: the check MUST propose an `add-weave` call that the permissions allow alone,
and the core MUST add no weave, write nothing to the registry, and start nothing for a run's call
before the person's yes to that call.

**`WEAVE-propose-held`.** The core MUST hold an `add-weave` call the check proposes among the
card's proposals, where the person reads its whole line and says yes or no. The person's yes MUST
cover that one call alone: its name, its file's real place, its port or any, and its needs as the
person read them, and only once. Any other call MUST fail as `Never` and MUST add nothing. When
the person says no, the run MUST hear it, and for the rest of the run the core MUST refuse, with
words that say so and with nothing proposed, a new call that names the same weave or the same
file.

**`WEAVE-propose-check`.** The host MUST check the weave's file with `stol check` before it asks
the core about an `add-weave` call, when the `stol` of the pinned release is on this device. It
MUST find that `stol` as the supervisor finds it, MUST give it a clean environment and at most 10
seconds, and MUST NOT hand it a file whose real place is outside the working folder. When the
check fails, the host MUST answer the call with the words `stol` wrote and MUST ask the core
nothing. When it passes, the person's line MUST say "checked by stol" and the release. The host
MUST drop any release the model wrote in the call.

**`WEAVE-propose-unchecked`.** When this device keeps no `stol`, the host MUST still ask the core,
and the person's line MUST say that nothing checked the weave.

**`WEAVE-propose-claim`.** The person's line MUST read each need as the character's claim,
whatever place the call names. A weave's file names nothing it reaches today, and Thread Flow
reads no threading for a weave a character proposes, so nothing confirms the place.

**`WEAVE-propose-apply`.** On the call the person's yes covers, the core MUST add the weave
through the person's own Settings add (`WEAVE-add`), as one Thread Flow runs, and MUST keep no
second way to add one. The weave's id MUST be the one its name makes: its ASCII letters and
digits in lowercase, each other run of characters one `-`, from its first letter on, at most 64
bytes, with no `-` at its end. Its file MUST be the absolute real place the core resolves the
call's path to inside the card's place, as for a file tool, and a path that leaves the place
MUST add nothing. With no port in the call, the program MUST bind port 0 on loopback at that
moment, take the port the system gives, and let it go. When the add holds, the run MUST hear the
weave's id and its address; when the registry refuses it, the run MUST hear the registry's own
words, and the core MUST add nothing. The server MUST look for the weaves to start after the add, as
after the person's own, so the weave starts with no restart (`WEAVE-runs-start`). The weave MUST
have no settings (`WEAVE-env`): the call states its needs as plain text and gives none, and the
person adds any later through Settings.

**`WEAVE-list-tool`.** A run's tool kit MAY hold the tool `weaves`, by which a character lists the
weaves Thread Flow knows. Its call MUST take no argument and MUST change nothing. The answer MUST
hold one line for each weave of the registry: its id, its name, its address, and either that
Thread Flow does not run it, or its file and its state, started or faulted with the fault's words.
The state MUST come from the weave's row of the `Settings` view. The answer MUST NOT hold a token,
the name of a token's variable apart from a fault that names it, or an absolute path on the
device: a file inside the working folder MUST be its path from that folder, any other file its
name alone, and a fault's words MUST hold no such path. The answer MUST NOT hold a setting's value
or, for a secret, the variable that holds it in the store (`WEAVE-env`). The permissions check MUST take the
call as it takes `ls` of the working folder. A character MUST have the tool only by its own tool
kit, and of the built-in templates only `weaver` MUST have it.

## 3. What is not protected

This spec makes no security claim, so it names no attacker.

- **A token in the environment.** The process can read every variable in its environment; the OS
  key store comes later.
- **A running weave's words.** Thread Flow shows a state's name, a `why`, and a record's fields as
  text. It does not check that they are true, and whoever can post to a weave can put words on a
  person's screen.
- **A weave someone else runs.** Thread Flow sends the card's words to the address the person
  gave. What that weave does with them is the weave's own.
- **An address without TLS.** An `http` address sends the token and the record in the clear. It is
  meant for a weave on the same device.
- **A record after it rests.** A running weave may move, change, or let go of a record after
  Thread Flow last read it. A view shows the last answer, and a kept reading is that answer as
  it was when the record came to rest.
- **A secret in a kept reading.** A record's fields are shown and kept as they are, within the
  view's bounds. Thread Flow does not look for a secret in them: a weave that puts one in a field
  puts it on the person's screen and in the data folder's store, until the reading is let go.
- **A lost change between reads.** A record that enters and leaves a state between two reads is
  seen only where it stands at the next read.
- **A weave that changes under a card.** A running weave started again with another weave answers
  for the new one. A record id from the old one may not be held.
- **A weave's words in a doer's task.** A finished record's `title` and `body` are written by a
  model from the person's words, and the doer reads them. They are marked as material, which a
  model may not heed. What the doer may do is held by its permissions, not by the mark.
- **Two writers at once.** Persistence's own specification already states this gap.

## 4. Tests

Each test's name or its doc comment holds the id it covers.

**`WEAVE-tests`.** The weave tests MUST cover every id of section 2, with one test for each
refusal of `WEAVE-validate` and of `WEAVE-read-refuse`, and one for each reason of `WEAVE-error`.
A test that reaches a running weave MUST use the fake or a recording, and never the network.

**`WEAVE-contract`.** One contract suite MUST run over the fake and over the HTTP adapter. It MUST
cover `WEAVE-calls`, `WEAVE-bounds`, `WEAVE-timeout`, `WEAVE-error`, and `WEAVE-key`.

**`WEAVE-property`.** A property test MUST hand reading arbitrary bytes and arbitrary JSON within
the stated sizes, and show that it answers a reading or a refusal and never panics, and that the
same bytes give the same answer.

**`WEAVE-ask-test`.** A test with a fake clock MUST count the reads of one waiting card and show
the times of `WEAVE-ask-backoff`. A test with a slow fake MUST show at most one read in flight
for each waiting card.

**`WEAVE-rest-test`.** One test for each kind of rest, and one for a resting state that says
none, MUST use a weave whose states' names appear nowhere in Thread Flow's code.

**`WEAVE-record-kept-test`.** A test MUST rebuild the core over the same persistence and compare
the card's whole view before and after, once for each kind of rest and once for a resting state
that says none.

**`WEAVE-stop-test`.** A test MUST start the server with a child that ignores the ask to stop,
stop the server, and show that no process the server started remains after ten seconds. One
such test MUST be of the supervisor alone, and one of the server as a whole, with a weave it
runs added through the `Settings` intent. For `WEAVE-stop-bound`, one test MUST use a clock for
the time of day that leaps, and show the five seconds still pass, and one MUST use a system that
refuses every ask and every forced shutdown, and show that the stop returns and says so.

**`WEAVE-left-test`.** The tests of `WEAVE-left` MUST use stand-ins for the `stol` process and
never the real one. One MUST show that a process left behind is stopped, and one that a process
whose id is noted but which is not the noted process is left alone: once for another start time
and once for another command line. One MUST be of the server as a whole: the test forces a shutdown of the built
program, and the next start on its data folder stops the process it left.

**`WEAVE-runs-test`.** The tests of `WEAVE-runs-start`, `WEAVE-runs-fault`, and
`WEAVE-runs-same-weave` MUST use a stand-in for the `stol` process and the fake or a loopback
stand-in for its health, and never the real `stol`.

**`WEAVE-tests-mutation`.** The repo's full run, `cargo xtask check`, MUST pass, including the
mutation check.

## 5. Questions for decision 0037

*Informative.* Decision 0037 moves a weave into a repository of its own, so this app holds no weave
of its own. Each line below reconsiders one line of section 2 whose text states a weave's
document format, the shape `stol` writes and not the app's. The question is the same for each: does
the app still need this, or can the weave say it? A yes or a no answers one question and is a new
decision; it edits no line here.

**`D1-1`.** `WEAVE-body` names what a weave's body must hold. Does the app still need this, or can
the weave say it?

**`D1-2`.** `WEAVE-token` fixes where a weave's token comes from. Does the app still need this, or
can the weave say it?

**`D1-3`.** `WEAVE-env` fixes a weave's settings, their order, and their four kinds of value. Does
the app still need this, or can the weave say it?

**`D1-4`.** `WEAVE-validate` fixes the bounds by which the service refuses a weave's id, name,
address, token variable, settings, and typed values. Does the app still need this, or can the weave
say it?

**`D1-5`.** `WEAVE-builtin` holds the design-loop weave inside the app, and its file under the data
folder, the one weave decision 0037 removes from the tree. Does the app still need this, or can the
weave say it?

**`D1-6`.** `WEAVE-runs` fixes the `runs` field of a weave's document, the file, and the port the
app starts such a weave by. Does the app still need this, or can the weave say it?
