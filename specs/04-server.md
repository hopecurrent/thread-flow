# The specification of thread-flow's server

**Reader.** Anyone who builds, tests, or runs thread-flow's server, with no earlier knowledge
of it. The server is the composition root that wires the [service](03-service.md) to real parts
and runs it. After reading, they can write the server, write its tests, or run it.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them,
and stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4.
The Summary and sections 1 and 3 are informative: they explain, and require nothing. Every
paragraph marked *Informative* is informative too, and so is every example.

## Summary

thread-flow's server is the composition root: the one place that makes the service's real parts
and wires them. The [service](03-service.md) is a library, and this server is what runs it. The
binary is `thread-flow-hub`, of the kind the field calls a "daemon": an operator starts it
once, and it runs until told to stop. The person never types it. The desktop app links the
service directly and does not run this binary. Where the desktop carries the service's door over
Tauri's commands and events, this server carries it over HTTP.

The server reads a command line and an environment, then starts: it opens the data folder,
opens persistence, opens the audit file, makes the protocol's token, and listens for the screens
on `127.0.0.1`. A screen posts an intent and reads the views the service sends back. A run starts
when a card's work is ready; rig, the Rust character library, runs the run's inner loop inside the
server. A card's local scripts and its folder's gate run inside an operating-system
sandbox: each writes only in the card's folder and in a folder for its temporary files, which goes
when it ends. The server writes a log of every event, one JSON object on a line.

The server knows thirteen options, and one of three exit statuses. It keeps its records in one
data folder, and writes the log to standard error and to a file for each day. It serves the
protocol behind a token, and takes an intent or a stream only from a screen that shows it.

## 1. Words

Every word that the [domain specification](01-domain.md), section 1, defines keeps its meaning
here. This server's own words follow.

| word | meaning here |
|---|---|
| server | thread-flow's server, the composition root that wires the service and runs it |
| protocol | the HTTP listener the screens reach the service through |
| intent | one request from a screen, as JSON: what the person asked for |
| view | one screen's whole content, as JSON, which the service computes and sends |
| screen | one page of the built screens, with a name it may give itself |
| token | the secret a screen shows once to use the protocol |
| session cookie | the cookie a screen gets for showing the token, which its later requests carry |
| data folder | where the server keeps its records |
| working folder | the folder a character may read and change, `DATA/work` unless named |
| persistence | the file that holds every entry of every card |
| audit file | the file that records every check the service made on an action |
| session file | one card's session, in the model host's format |
| model | the AI a run asks: `PROVIDER/MODEL` |
| character | the name the person's runs act under |
| sandbox | the operating-system walls a card's local scripts run inside |
| script | one local command a card runs, inside the sandbox |
| stop | the server's clean end, which the shell or a signal asks for |

## 2. Requirements

### 2.1 The command line

**`PROG-help`.** When `--help` or `-h` appears in the command line, the server MUST print
the help to standard output, MUST end with exit status 0, and MUST read no further. The help
MUST be these lines and nothing else.

```text
thread-flow-hub: thread-flow's server.

Usage: thread-flow-hub [OPTIONS]

Options:
  --data DIR         Where the records are kept. Default: the person's data
                     folder for thread-flow on this system.
  --folder DIR       The working folder characters may read and change.
                     Default: DATA/work.
  --port N           The port of the protocol, on 127.0.0.1. Default: 1421.
  --screens DIR      The built screens to serve. Default: none served.
  --node PATH        The Node program that runs the sandbox runtime.
                     Default: node.
  --sandbox FILE     The sandbox runtime's entry file. A card's local scripts
                     run inside it, and with none given they are refused.
  --script-read DIR  A folder a card's local scripts may read, besides the
                     working folder, such as a toolchain's. Scripts run
                     only with --sandbox. May be given more than once.
  --model NAME       The model characters use: PROVIDER/MODEL, as rig's catalog
                     names it. The provider's key comes from its variable,
                     such as OPENROUTER_API_KEY, on a line NAME=value of
                     the file DATA/env, or in the environment. Default:
                     $THREAD_FLOW_MODEL, or none, and then no character runs.
  --character NAME   The name of the person's character. Default: character.
  --allow-origin URL An origin, besides the server's own and the shell's,
                     whose pages may use the protocol: a developer's server
                     for the screens. May be given more than once.
  --poll SECONDS     How often the folders outside are polled for what
                     happened to a card's work. Default: 60. Zero turns the
                     poll off.
  --log LEVEL        How much the log says, on standard error and in a file
                     a day in DATA/logs: error, warn, info or verbose. Each
                     level shows the levels before it. Default: warn. Each
                     line is one JSON object.
  --network          Log every network access as well: the protocol's
                     listener and each request it serves, and each HTTP
                     request a character's model makes.
                     Never a header, a query string or a body.
  --tape             Keep a tape of everything that crosses the service's edge,
                     in DATA/tapes, for a test to replay: each event, each
                     call through a port with its answer, and each view.
                     It holds what the person and the models wrote.
  --record-context DIR
                     Record each model request and its answer, whole, one
                     file for each run in DIR, for a person to read. Off by
                     default, and never a line in the log; a recording is
                     its own file, as a tape is.
  --migrate          Bring persistence in DATA forward to the shape this build
                     holds, keeping a copy of it as it was beside it, and
                     exit. A start does the same by itself; this does it
                     ahead of time.
  -h, --help         Print this help.
  -V, --version      Print the version.

The protocol takes intents only from a screen that shows its token. The
server makes a token at each start and keeps it in DATA/protocol.token,
unless THREAD_FLOW_TOKEN in the environment holds one of 32 characters or more.

Exit status: 0 after a clean stop, 2 for a bad command line, and 3 when the
server cannot start.
```

**`PROG-version`.** When `--version` or `-V` appears in the command line, the server MUST
print `thread-flow-hub ` and its version, MUST end with exit status 0, and MUST read no
further.

**`PROG-options`.** The server MUST know these options. It MUST take each option's value
from the next argument, and MUST accept an option anywhere in the command line.

| option | its value | when absent |
|---|---|---|
| `--data DIR` | the data folder | the person's data folder for thread-flow on this system |
| `--folder DIR` | the working folder characters may read and change | `DATA/work` |
| `--port N` | the protocol's port, a number from 1 to 65535 | 1421 |
| `--screens DIR` | the folder of built screens to serve at the root | none served |
| `--node PATH` | the Node program that runs the sandbox runtime | `node` |
| `--sandbox FILE` | the sandbox runtime's entry file | the server refuses a card's scripts |
| `--script-read DIR` | a folder a card's scripts may read, given at most 16 times | none |
| `--model NAME` | `PROVIDER/MODEL` | `$THREAD_FLOW_MODEL`, or none, and then no character runs |
| `--character NAME` | the person's character, 1 to 64 bytes | `character` |
| `--allow-origin URL` | an origin that may use the protocol, given at most 8 times | the server's own origin and the shell's |
| `--poll SECONDS` | how often the outside is polled, in whole seconds; zero turns it off | 60 |
| `--log LEVEL` | `error`, `warn`, `info`, or `verbose` | `warn` |
| `--network` | none | the log holds no network access |
| `--record-context DIR` | the folder to record the model boundary in, one file for each run | no recording |

**`PROG-options-strict`.** The server MUST treat as an error an option it does not know,
an option without its value, an option given with a value that does not fit its rule, a
`--script-read` given more than 16 times, and an `--allow-origin` given more than 8 times. It
MUST NOT guess a near option. It MUST treat `--port 0`, an empty or over-long `--character`, a
`--model` that is not `PROVIDER/MODEL`, an `--allow-origin` that does not
start with `http://` or `https://` or that ends with `/`, and a `--log` that names no level as
errors.

**`PROG-script-stol`.** When the `stol` binary of the pinned release is in the data folder
(`WEAVE-pin`), the server MUST add the folder that holds it to the end of each script's `PATH` and
MUST let the script read and run that one file, and it MUST change nothing else of what a script
may read, write, or reach, and nothing at all when the binary is not there.

**`PROG-script-git`.** The server MUST give each script an empty git configuration in place of the
person's and the system's, and MUST NOT let a script read theirs: git ends with an error when a
configuration is there that it may not read.

**`PROG-env`.** The server MUST read the model's name from `--model`, and without it from
`THREAD_FLOW_MODEL`, in the process's environment or in the data folder's `env` file
(`PROG-env-file`); a name neither holds leaves the model the person's default character runs on,
if there is one, and otherwise none, and then no character runs (`BOOT-none`). It MUST read the
protocol's token from `--data`'s `protocol.token`, or from
`THREAD_FLOW_TOKEN` when that holds 32 characters or more of letters, digits, `-`, and `_`. It
MUST take an empty variable as not given.

**`PROG-env-file`.** At its start the server MUST read the file `env` in the data folder, when
there is one, once. A line is `NAME=value`, a comment that starts with `#`, or empty; the space
around the name and around the value is not part of them, and everything else of the value is
taken as it is written, quotes too. A name in the file MUST win over the same name in the
process's environment, wherever the server reads a provider's key or address, the model's name, a
weave's token, or a weave's secret setting; a weave the server starts MUST have a name of the file
in its environment only as its token variable or a setting of its own takes it
(`WEAVE-start-env`). A card's script
MUST NOT have them. The server MUST NOT start while an account other than the person's can read or
write the file, and MUST then say so with the command that closes it; nor while a line is none of
the three, and MUST then name the line by its number and not show it. No value of the file may be
in a log, a view, an error, a tape, or persistence. When a provider's key is missing, the server
MUST tell the person the file's place and the name to write. It MUST NOT make the file.

**`PROG-data-default`.** When `--data` is absent, the server MUST take the data folder
from `%APPDATA%\thread-flow` on Windows, from `~/Library/Application Support/thread-flow` on a
Mac, and from `$XDG_DATA_HOME/thread-flow` or `~/.local/share/thread-flow` elsewhere. It MUST
treat a home variable that is not set as an error.

### 2.2 The exit status

**`PROG-exit`.** The server MUST end with one of these statuses: 0 after a clean stop, 2
for a command line it cannot read, and 3 when it cannot start. On status 3 it MUST print one
line naming what it could not do. On status 2 it MUST print one line naming the option or value
it refused.

### 2.3 The protocol

**`PROG-listen`.** The server MUST listen on `127.0.0.1` at `--port`, and MUST serve
nothing on any other address.

**`PROG-paths`.** The server MUST answer these addresses. With `--screens`, it MUST serve
that folder's files at every other address.

| address | method | what it does |
|---|---|---|
| `/intent` | POST | takes one intent, hands it to the service, and answers 202 at once |
| `/session` | POST | takes the token and answers with the session cookie |
| `/views` | GET, HEAD | sends the views as a server-sent event stream |

**`PROG-token`.** The server MUST take an intent and open a stream only from a screen
that shows the token, in the `x-token` header or in the session cookie. It MUST make a token of
32 random bytes in hex at each start, and MUST keep it in `DATA/protocol.token`, open to the
person's account alone, unless `THREAD_FLOW_TOKEN` names one. It MUST compare the token in a
time that does not depend on where two tokens differ.

**`PROG-screen`.** The server MUST take a screen's name from the
`x-thread-flow-screen` header or the stream's `screen` query, and MUST keep a name of 1 to 64
ASCII bytes; any other name is no name.

**`PROG-views`.** The server MUST send each view as one server-sent event, and MUST send
a view addressed to one screen to that screen alone. It MUST keep at most 8 streams open at
once, and MUST refuse a ninth with 503 and a `Retry-After` of 5 seconds. It MUST keep at most
256 views for a screen that reads slowly, and MUST end a stream that falls further behind, so
the screen asks again.

**`PROG-guard`.** The server MUST refuse a request whose `Host` is not `127.0.0.1:PORT`
or `localhost:PORT`, and a request whose `Origin` is neither the server's own nor one named by
`--allow-origin`. It MUST answer a preflight from an allowed origin, and MUST set the content security
policy, `X-Content-Type-Options: nosniff`, and `Referrer-Policy: no-referrer` on every answer.

**`PROG-error`.** The server MUST answer an HTTP error with one JSON object that holds
`error` and one plain sentence, and with the status the error names.

**`PROG-body`.** The server MUST refuse an intent larger than 16,384 bytes with 413.

### 2.4 The data folder

**`PROG-data-folder`.** The server MUST keep these in the data folder, and MUST make the
folder when absent.

| file | what it holds |
|---|---|
| `thread-flow.sqlite` | every entry of every card, only added to |
| `sessions/card-N.jsonl` | card N's session, in the model host's format |
| `audit.jsonl` | every check the service made on an action |
| `protocol.token` | the protocol's token for this start |
| `logs/` | the log, a file for each day in UTC, the newest seven kept |
| `work/` | the working folder, unless `--folder` names another |
| `stol/TAG/stol` | the `stol` binary of the pinned release TAG, fetched and checked by `cargo xtask stol` (`WEAVE-pin`) |
| `weaves/ID/threading.json` | the threading of the weave ID that the server runs (`WEAVE-threading`) |
| `weaves/ID/records.journal` | the records of that weave, which the running weave keeps (`WEAVE-stop`) |
| `weaves/ID/process.json` | the note of the `stol` process the server started for that weave, while it runs (`WEAVE-left`) |
| `own-words/` | the program's own words, laid out at each start (`KB-builtin`) |
| `knowledge/index.sqlite` | the knowledge index, derived from the covered folders (`KB-start`) |

**`PROG-one-writer`.** The server MUST take the data folder for its own start, and MUST
refuse to start when it cannot open persistence or write the audit file.

**`PROG-contract`.** From thread-flow's first release, whoever changes the server MUST
keep every option, address, and exit status that this doc gives. Before that release, whoever
changes one MUST change this doc in the same commit.

### 2.5 The log

**`LOG-line`.** The server MUST write each event as one line: one JSON object in UTF-8,
with one line feed after it. A field's text MUST NOT end the line early, whatever characters it
holds.

**`LOG-fields`.** Every line MUST hold `timestamp`, `level`, `event`, and `target`. `timestamp`
MUST be the time in UTC, to the microsecond. `event` MUST be the event's name. `target` MUST be
the part the event came from. The event's own fields MUST sit beside them.

**`LOG-names`.** An event's name MUST stay the same text, MUST hold no data, and MUST change only
by a change to this doc.

**`LOG-levels`.** The server MUST know four levels: `error`, `warn`, `info`, and
`verbose`. A level MUST show itself and every level before it. `verbose` MUST be the library's
`DEBUG`. `warn` MUST be the level when `--log` names none.

**`LOG-words`.** A line below `verbose` MUST NOT hold what a person or a model wrote. Such a
field MUST be absent from the line.

**`LOG-rig`.** The events of rig's crates MUST appear at `warn` at most, whatever the level,
since their lower levels can carry what a person or a model wrote outside `LOG-words`.

**`LOG-trace`.** When a run starts, the server MUST make a trace id of 32 hex characters,
and MUST write it as `trace` on every line of that run until the run settles.

**`LOG-spans`.** The server MUST open a `run` span, with the card and the trace id, for
each event of a run the service handles, and a `handle` span, with the event's kind, for the service's
handling of one event. A line written while the service handles an event MUST hold the span it
happened in and every span around it.

**`LOG-stream`.** The server MUST write each line to standard error and to a file. It
MUST keep the files in `logs` in the data folder, one file for each day in UTC, and MUST keep
the newest seven. A second start on the same day MUST add to that day's file. A line written
before the data folder opens MUST reach standard error alone.

**`LOG-folder`.** The server MUST make the `logs` folder open to the person's account
alone.

**`LOG-events`.** The server MUST write the events of the table in section 2.6. A line of
a run MUST carry the run's `card` and `trace`.

**`LOG-fault`.** The server MUST write a fault as an `error` line named `fault`, with the
part it came from and its card. It MUST write the fault's words only at `verbose`.

**`LOG-network`.** With `--network`, the server MUST write each network access as an
`info` line with the target `network`, under OpenTelemetry's field names. It MUST write the
protocol's listener, each request the protocol serves, and each HTTP request a run's model
makes through rig's providers.

**`LOG-network-clean`.** No line MUST hold a header, a query string, or a body.

**`LOG-secret`.** No line MUST hold a secret, a token, a password, or a key. A line that names a
file MUST name the file alone, and not the path that holds the person's name.

**`LOG-no-telemetry`.** No line MUST leave the device.

**`LOG-contract`.** From thread-flow's first release, whoever changes the server MUST keep
every event name, field name, level, and filename that this doc gives. Before that release,
whoever changes one MUST change this doc in the same commit.

### 2.5b The recording

**`RECORD-flag`.** With `--record-context DIR`, the server MUST record each model request and
its answer, whole, one file for each run in `DIR`, numbered on from the recordings already
there. Without the flag it MUST record nothing.

**`RECORD-whole`.** A recorded request MUST hold the model, the messages, and the tool schemas
the request carried, and each recorded answer MUST hold what the model answered, with the time
each took. A recording MUST hold no header, secret, token, password, or key.

**`RECORD-not-log`.** A recording MUST NOT be a line in the log. It MUST be its own file, as a
tape is, since a log line holds no body (`LOG-network-clean`).

**`RECORD-folder`.** The server MUST make the recording's folder open to the person's account
alone, since a recording holds what the person and the model wrote.

### 2.6 The events

*Informative.* This table is the list `LOG-events` binds.

| event | level | when |
|---|---|---|
| `program.started`, `program.stopped` | info | the server's start, with its version and options, and its stop |
| `protocol.listening` | info | the listener is up: its address and port |
| `protocol.token.kept` | info | the server made a token and kept it in the data folder, in the file `token_file` names |
| `protocol.stream.opened`, `protocol.stream.closed` | info | a screen's stream of views opens or closes, with the screen's name and the count |
| `protocol.stream.refused` | warn | the protocol refused a screen's stream, since it holds as many as it can |
| `intent.taken` | info; verbose for `show` | an intent reached the service: its kind, its card, and its move or decision |
| `cardmaker.trace` | warn | the card maker's path on a `say` intent, in `step` steps: the intent's payload as it arrived (`intent.say.received`), the views it made and any refusal (`intent.say.handled`), then the values `start_card_maker` decides on — the role's character and model (`role_character`, `role_model`), the drafts at work and the refusal it would answer (`start_card_maker.gates`), and the session's entries, first weave, and draft prompt (`start_card_maker.reads`); for reading a run refused before any model call |
| `run.started` | info | the service sent a run to the host: the card, the new trace id, the model |
| `run.settled` | info | the host ended a run: the ending, the model time in `spent_ms`, the whole time in `ms` |
| `run.stop.sent` | info | the service told the host to stop a run |
| `alarm.taken` | verbose | a run's alarm went off, with its card and trace id; the service then looks at its own clock |
| `outside.taken` | info | an outside fact reached the service: its `folder`, its kind in `fact`, its id in `fact.id`, and the sha in `fact.sha` |
| `outside.polled` | verbose | the poller asked each folder for what happened outside |
| `weave.read` | verbose | a read of a waiting card's record reached the service: its `card`, and what it showed in `seen`, one of `moving`, `resting`, `trouble`, and `gone`; never a state's name or a field |
| `host.ready` | info | the model host is ready, with the versions it named |
| `host.record` | verbose | each other record from the host, by kind |
| `question.asked`, `question.answered` | verbose | each question of a run by kind, and its answer with the outcome and the time |
| `script.started`, `script.ended` | info | a card's script, with its exit status in `code` and its time |
| `source.opened`, `source.landed`, `source.discarded` | verbose for opened; info | a card's place opens, and its change lands or goes; in the working folder in place, landing has nothing to land |
| `fault` | error | a fault the service made |
| `screen.dumped` | info | a screen dumped the page it drew into the data folder's `dumps/`: the dump's number in `dump`, and `why`, such as `draw` or `alert`; the app writes it, with `THREAD_FLOW_DUMP=1` |
| `model.warmed`, `model.warm.failed` | info; warn | the model a card's run takes is on the device, and the start loaded it before any request: the model and `ms`, and when it did not load, `why` |
| `knowledge.indexed`, `knowledge.index.failed` | info; warn | the background run after the start indexed the built-in base in `knowledge`, with its `state` and `ms`, or did not, with `why` (`KB-start`) |
| `model.unready` | warn | the model a card's run takes cannot run: thread-flow ships no profile by its provider's name, or the profile's key is not in the environment; the model, and `why` |
| `model.context.small` | warn | the model a card's run takes is on the device, and the host runs it with less context than a card maker's run needs: the model, and `why`, which names the context read and what the run needs (`DOOR-context`) |
| `store.migrated` | info | persistence held an older shape and came forward, at the start or with `--migrate`: `from` and `to`, and the copy of the older persistence, by its filename in `backup` |
| `tape.started` | info | the service keeps a tape of its edge, with `--tape`: the tape's number in `tape`, its folder under the data folder's `tapes/` |
| `context.started` | info | the server records the model boundary, with `--record-context DIR`: the recording's number in `recording`, its file under `DIR` |
| `note` | any | a sentence of the server's own, in `text` |
| `net.listening` | info | the protocol's listener is up: `server.address`, `server.port` |
| `net.request.served` | info | the protocol answered a request: the method, `url.path`, the status, `ms` |
| `net.request.sent` | info | an HTTP request of a run's model ended: the method, `server.address`, `server.port`, `url.path`, the status or `error.type`, `ms`, and the run's `card` and `trace` |

## 3. What is not protected

This doc makes no security claim, so it names no attacker.

**What the server's rules do protect.** The token keeps the protocol to a screen that
showed it; the `Host` and `Origin` checks keep a page on the web from reaching the person's
cards by naming the loopback address; the log keeps a secret out and stays on the device;
persistence is the person's own.

**What they do not protect.**

- **A process that runs as the person.** The token file is open to the person's account alone,
  and nothing here hides it from a process that already runs as the person.
- **A key in the file `env`.** It is plain text, open to the person's account alone. Every command
  of every weave the server starts has it in its environment. The device's keychain and the model
  door for weaves replace it (decision 0024).
- **A screen that holds the token.** The protocol takes any intent from a screen that showed
  the token, and cannot tell one screen from another.
- **The model's provider.** A run's request leaves for the provider's address, and the provider
  can tie the request to the person. The AI route is not built.
- **A decision the service makes with no port.** A decision inside the service that calls no port
  writes no log line.
- **The model host between two questions.** Its turns, tool calls, and retries write no log
  line.
- **A request outside rig's providers.** A request a card's script makes, or one another library
  makes, writes no `net.request.sent` line.
- **A card's script's sandbox.** The log holds no network refusal from it.
- **Two servers on one data folder.** One server writes a data folder at a time, and no
  rule here holds two apart.

## 4. Tests

**`PROG-tests-cover`.** The server's tests MUST cover every id of section 2 but
`PROG-help`'s text, `PROG-contract`, and `LOG-contract`. Each test's name or its doc comment MUST
hold the id it covers, and its name MUST say what it checks.

**`PROG-tests-help`.** A test MUST hold the help text to `PROG-help`.

**`PROG-tests-events`.** A test MUST hold the table of section 2.6 to the events the server
writes, so that an event without a row in this doc fails a test.

**`PROG-tests-mutation`.** The repo's full run, `cargo xtask check`, MUST pass. It includes a mutation
test: a tool changes each line of the code in turn, and at least one test MUST fail for each
change.
