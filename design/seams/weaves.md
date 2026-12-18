# The weaves seam

**Question.** How does a card's work go into a weave that runs outside Thread Flow, and come back,
without Thread Flow knowing that weave by its states' names or keeping its records?

**Answer.** A weave is a resource: one weave running, as one process of the `stol` binary, at one
address, with one token and its own records. The seam reaches it through one port with six calls,
reads the weave as written with a pure function, and lets a card wait on one record with the wait
it already has. What the card does next follows the kind of rest the weave says, `finished`,
`failed`, `returned`, or `forwarded`. The port is `thread_flow_ports::Weave`; the HTTP adapter is
`thread_flow_server::weave::HttpWeave`; the fake is `thread_flow_testkit::weave::FakeWeave`; the one
contract suite is `thread_flow_testkit::weave_contract`. The composition root makes the one
adapter and hands it to the core, except in a session that keeps a tape, where every call of the
port fails. The root also starts each weave Thread Flow runs, with
`thread_flow_server::weave_runs`, and stops it at its stop.

The requirements are `WEAVE-*` in [`specs/11-weaves.md`](../../specs/11-weaves.md). ADR 0021
has the decision and what is still open; ADR 0023 changes one part of it, the reading of a record
at rest, which Thread Flow now keeps as a copy.

## What the seam owns

- the resource kind `weave`: an address and the name of the token's variable, and, for a weave
  Thread Flow runs, its file and its port
- the port to a running weave, its messages, its sizes, its timeout, and its one error
- the reading of a weave: its start, its states, and each state's `why` and kind of rest
- the send of a card's words as one record, and the wait on that record
- the loop that reads a waiting card's record
- the weave a card goes through before its doer starts, and the task its doer then gets
  (`thread_flow_service::first`)
- the `stol` process Thread Flow starts and stops

It does not own a record. A record lives in the running weave, and what Thread Flow keeps of
one at rest is a copy for showing (`WEAVE-record-kept`). It does not own the weave's
states: they are data the weave serves. It does not own where a forwarded record goes next;
ADR 0021 leaves that open.

## The sides

| side | what it knows |
|---|---|
| `domain` | `weave` is a resource kind |
| `service` | a weave's body; the reading; the send, the wait, and what each kind of rest does to a card; it depends on `ports`, never on HTTP |
| `ports` | the six calls, their messages with their largest sizes, and the one error |
| `server` | the HTTP adapter, the loop that asks, the pin of `stol`, the threading, and the process |
| `testkit` | the fake, which follows a weave given as data, with one trouble for each error reason |
| `protocol` | the `Weave` view, and the weave rows and operations of `Settings` |
| `screens` | the Settings section and the screen of one weave |

## What crosses

Thread Flow asks and the running weave answers. Nothing crosses the other way: Thread Flow takes
no request from a weave.

| call | down | up |
|---|---|---|
| health | nothing | that it runs, the build, the weavecode version, the weave's name and SHA-256 |
| the weave | the token | the weave as written |
| post a record | the token, the card's words, an idempotency key, optionally a state | the record id |
| get one record | the token, the record id | the record: its state, since when, its fields |
| patch one record | the token, the record id, a JSON object | the record after the patch |
| the records of one state | the token, a state's name | the records in it |

Each message has a stated largest size, 2 MiB for a body, which is also the most a running weave
takes (`WEAVE-bounds`). Thread Flow trusts the weave for nothing but data: a state's name, a
`why`, and a record's fields are shown as text and never followed (`WEAVE-shown-as-text`). The
weave trusts whoever holds its token.

## The pattern each piece follows

| piece | pattern | ids |
|---|---|---|
| the port and its adapter | Ports and adapters | `WEAVE-port`, `WEAVE-calls`, `WEAVE-adapter` |
| the HTTP adapter, the one module that talks to a running weave | Gateway | `WEAVE-adapter`, `WEAVE-error` |
| the fake in the testkit | Fake | `WEAVE-fake` |
| one suite over the fake and the adapter | Contract test | `WEAVE-contract` |
| reading a waiting card's record | Poller | `WEAVE-ask-again`, `WEAVE-ask-backoff`, `WEAVE-ask-trouble` |
| the key on a post | Idempotency Key | `WEAVE-key`, `WEAVE-send-key` |
| the longest wait on every call | Timeout | `WEAVE-timeout` |
| reading a weave | Pure function | `WEAVE-read`, `WEAVE-read-rest`, `WEAVE-read-refuse` |
| starting and stopping `stol` | Supervisor | `WEAVE-start`, `WEAVE-stop`, `WEAVE-stop-bound`, `WEAVE-stop-signal`, `WEAVE-left` |
| the weave a card goes through first, and where the card stands | Derived state: one kept id, the rest from the entries and the kept reading | `WEAVE-first-set`, `WEAVE-first-task` |
| wiring the adapter | Composition Root | `WEAVE-adapter` |

The org's rules these hold to: `design-port-for-volatile-dependency`,
`design-no-port-for-stable-dependency` (reading has no port),
`design-fake-and-contract-test-per-port`, `design-one-composition-root`,
`protocol-bounded-sizes`, `protocol-one-error-shape`, `runtime-exponential-backoff`,
`runtime-one-request-in-flight`, and `runtime-stop-stops-everything`.

**Departs.** The Poller departs from `runtime-events-over-polling`. A running weave can tell: an
adapter of its threading hears what it says. Thread Flow cannot yet hear, because it takes no
request from outside. So it asks, one read in flight for each waiting card, from two seconds
doubling to sixty. The reason stands beside the loop. The later fix is Thread Flow as an adapter
that hears; ADR 0021 names it. No Circuit Breaker stands here: the backoff's cap is the bound, and
the weave is on the same device in the first version.

## The weave is read, never known

Reading is a function from the weave's bytes to a reading: the weave's `why`, its start, and each
state with its `why`, its kind of rest, and whether it has a way out. It does no IO and has no
port. The service asks the reading two things about a record's state: is it a resting state, and
of which kind. No code names a state (`WEAVE-no-names`), so the design loop, the first weave
shipped, is data like any other.

A weave that says no `rests` still works. A state with no `rests` and no way out is a resting
state with no kind, and the card shows the state's name and the record's fields as they are
(`WEAVE-rest-none`).

## The card and the record

```mermaid
sequenceDiagram
  participant C as card
  participant S as service
  participant W as running weave
  C->>S: send the card's words
  S->>W: post a record, with a key
  W-->>S: the record id
  S->>S: wait: Work, naming the weave and the record
  loop one read in flight, 2 s doubling to 60 s
    S->>W: get the record
    W-->>S: its state and fields
  end
  S->>C: by the kind of rest
```

The card keeps the weave's id and the record id in its wait (`WEAVE-send`). The wait is
`WaitOn::Work`, so the assignment gains no state (`WEAVE-wait`, `ASG-wait`).

When the record comes to rest, the service keeps the reading the card shows: the two ids, the
state's name, its kind of rest, its `why`, and the fields as text within the view's bounds
(`WEAVE-record-kept`, ADR 0023). It is one setting for each card, `weave-reading-N`, written by
`thread_flow_service::weaves::keep`, and the card's view of a record at rest is drawn from it and
from nothing in memory, so a restart shows the same. A newer rest replaces it. It is let go when
the person's answer is sent, when the card is sent again, and when the weave is removed. Nothing
is sent from it: the running weave owns the record (`WEAVE-record-outside`).

| the record's state | what the card does | ids |
|---|---|---|
| not a resting state | keeps waiting; shows the state's name and `why` | `WEAVE-ask-moving` |
| `finished` | the wait ends `finished`; shows the fields as the result | `WEAVE-rest-finished` |
| `failed` | the wait ends `failed`; a fault with the state's name and `why` | `WEAVE-rest-failed` |
| `returned` | waits on the person, with the reasons; the answer goes back as one patch | `WEAVE-rest-returned`, `WEAVE-answer`, `WEAVE-answer-failed` |
| `forwarded` | the wait ends `finished`; says the weave forwarded it | `WEAVE-rest-forwarded` |
| resting, no `rests` | the wait ends `finished`; shows the name and the fields as they are | `WEAVE-rest-none` |
| no longer held | the wait ends `failed`, with a fault | `WEAVE-ask-gone` |

A person sends a card from the card's own screen: the card's view holds the id and name of each
weave the person has added, and the screen offers the send for a card that is past its draft,
does not wait, and has no character at work (`WEAVE-send-intent`). While the card waits on its
record, the view says so, and the screen says that the card waits on the weave, with the state
the record was last read in (`WEAVE-ask-moving`).

A running weave tries the ways out of a record's state again after a patch, so a returned record
moves on when the person's answer opens one. A record at rest never accepts a card; only the
person does (`WEAVE-rest-not-done`).

## The view of one weave

`thread_flow_service::weave_view` builds the `Weave` view (`WEAVE-view`): one call for the weave
as written, the reading, and one call for the records of each state, in the order written, so at
most 1,001 calls. It stops at the first call that fails, and the view then holds the reason and no
state (`WEAVE-view-trouble`). A record's fields never enter the view. The port refuses the records
of a state over 1,000 records or 2 MiB, so such a state shows none and says it has more
(`WEAVE-view-bounds`).

The screen is `app/screens/src/screens/weave.ts`, at the fragment `#weave/<id>`, reached from the
weave's row in Settings. It shows every word of the weave as a text child, never as a link, an
attribute, or markup (`WEAVE-shown-as-text`).

## The token

The body names the variable; the token is read from the environment at each call and is in no
body, view, entry, log, trace, threading, or export (`WEAVE-token`, `policies/security.md`). A
missing or empty variable is the error `NoToken`, an expected failure and not a retry storm.

## Running a weave

Thread Flow takes `stol` from one release, written in one place, `stol.pin` (`WEAVE-pin`, ADR
0022): the release's tag, and the SHA-256 of each of its assets. `cargo xtask stol` downloads the
asset for the machine's platform with the device's own `gh`, checks its SHA-256 against the pin
before it unpacks it, and keeps the one file as `DATA/stol/TAG/stol`, or `stol.exe` on Windows:
the name `thread_flow_system::program_file_name` gives, which `thread_flow_server::stol::binary`
asks once for the server, the sandbox, and xtask. It builds nothing, and an asset with another
SHA-256 leaves nothing behind. The pinned release must take `--stop-with-stdin`, the option the server
starts every weave with; a `stol` that ends at once and names that option in its words is a fault that
says the pinned release may be older than Thread Flow needs, with its tag (`WEAVE-pin`). The checksum is in the pin because the
release's own `SHA256SUMS` shows only that a download is whole, and the pin's shows it is the
asset that was pinned. `thread_flow_server::stol` says where the binary is. It writes
one threading under the data folder (`WEAVE-threading`), as `weaves/ID/threading.json`, with
`thread_flow_server::threading`: a pure function makes the text, and the files port writes it. The
threading names the token's variable and no adapter. It starts one process for each weave it runs
and asks its health until it answers (`WEAVE-start`), and stops every such process when it stops
(`WEAVE-stop`). A stopped weave keeps its records in its own data file.

`thread_flow_server::supervisor` is that Supervisor. The composition root makes one, with the
binary `thread_flow_server::stol::built` names, the clock, and a wait, and hands it to
`thread_flow_server::weave_runs`, which keeps the processes in step with the registry on a thread
of its own. A weave whose body holds `runs`, its file and a port, is one Thread Flow runs
(`WEAVE-runs`); its address is loopback at that port, filled in when it is added. At the server's
start, and after each Settings operation, the runner starts each such weave it has not tried and
stops each it started that is gone (`WEAVE-runs-start`). A weave that does not start stops
nothing: why is kept in the registry, in memory, and shown on the weave's row in Settings, on its
own screen, and by its test (`WEAVE-runs-fault`). A weave that starts must be the one its file
holds: the SHA-256 of its health is the file's, or another process answers at the port, the child
is stopped, and that is the fault (`WEAVE-runs-same-weave`). A session that keeps a tape starts no
weave. At its stop the root stops the runner, which stops every process before the server ends; a
start that still waits gives up at once. The health it asks goes through the weave port, so the
root hands in the HTTP adapter and a test hands in a double. The server asks a process to stop first, and five
seconds later forces a shutdown of everything it started and the process itself, so none remains
after ten. The server asks it by closing its standard input, which it holds as a pipe from its start
with `--stop-with-stdin`, the same on every system. Each request the system sends a program to
stop begins that stop: on Unix the interrupt, SIGTERM and SIGHUP; on Windows Ctrl-C, Ctrl-Break,
the console closing, and a log-off or a shut-down where Windows passes them on
(`WEAVE-stop-signal`, `design/seams/system.md`). The stop itself always ends
(`WEAVE-stop-bound`): its two waits count by the steady clock, which does not move while the
device sleeps, and by a count of looks, and a process the system will not stop is given up on
and said. The supervisor waits through `Pause`, tells the time of a start through the clock
port, and asks and ends each process through `Stops`, so a test stands in each.

Thread Flow is an app on a person's device, and an app is force-quit and crashes. An app forced to shut down
cannot stop its weaves itself: its end closes each weave's standard input, and a `stol` started
with `--stop-with-stdin` stops then. What still runs, as a `stol` an earlier build started without
that option, the next start stops, so the server notes each process it starts, as `weaves/ID/process.json`: its id and the time
the system says it started (`thread_flow_server::leftover`, `WEAVE-left`). The runner's thread
reads the notes before its first look. A process is the app's own only when a process of that id
runs, started at the noted time, and has a command line that ends with `--host` and that weave's
threading under this data folder; the runner then stops it by the same steps. A process whose start
the system does not say is never taken as the app's own. A note written by an earlier build holds
the start time as `ps` said it in UTC; the runner still reads it, and it matches a process that
started in that second or the next, so the runner still stops a `stol` such a build left. The
runner leaves anything else alone and removes its note: an id the system gave to another process fails the start time or the
command line. No process is found by its name. The token is
read from the server's environment and set in the process's environment under the name the weave
gives; no argument holds it. The process gets nothing else of the server's environment but what a
program needs to run on the system (`thread_flow_system::kept_environment`) and the weave's own
settings, typed or secret (`WEAVE-env`, `WEAVE-start-env`): the commands a weave runs find what
they need there, and a key the server holds for something else stays out of them.

A weave's folder checks itself with `stol check` and `stol test`, as its `local` scripts and its
gate, and those run in the sandbox every script runs in. So the runner looks for the binary
`thread_flow_server::stol::built` names each time a script starts. When it is there, the folder
that holds it goes at the end of the script's `PATH`, after the folder's own tools, and the
sandbox lets the script read and run that one file (`PROG-script-stol`). Nothing else of the
sandbox changes: both commands run their cases in process, and need no network and no write
outside the working folder. When it is not there, the script gets the shell's own "not found",
and the end of its output says to run `cargo xtask stol`.

### What `cargo xtask stol` stands on

`cargo xtask stol` takes the one file out of the asset in Rust, so no `tar` or `unzip` program
need be on the device, and the bytes it unpacks are the bytes whose SHA-256 it checked (ADR 0025,
point 5). The check of each library against crates.io and OSV ran on 2026-12-17
(`decided-library-acceptance-criteria`).

| library | what it does here | version | license | last release | use | warning |
|---|---|---|---|---|---|---|
| `tar` | reads the asset packed as a tar archive, for macOS and Linux, and gives the file its mode | 0.4.47 | MIT OR Apache-2.0 | 2026-12-14 | 335.7 million downloads | a version that starts at 0 |
| `flate2` | takes the gzip off that tar archive | 1.1.11 | MIT OR Apache-2.0 | 2026-11-06 | 989.6 million downloads | none |
| `zip` | reads the asset packed as a zip, for Windows | 9.9.0 | MIT | 2026-11-28 | 401.8 million downloads | none |

None has a known vulnerability in OSV for its version, each is pure Rust and runs on every system
the design names, and none sends anything anywhere. Each is the most used crate for its packing.

## No new table

A weave is a new value in the resource table's `kind` column. Persistence gains no table and no
column, and holds no weave as written. Of a record it holds the two ids, in the wait's name, and
the kept reading of it at rest, as a setting.

## The ids this seam carries

`WEAVE-kind`, `WEAVE-body`, `WEAVE-token`, `WEAVE-validate`, `WEAVE-add`, `WEAVE-test`,
`WEAVE-remove`, `WEAVE-settings`, `WEAVE-port`, `WEAVE-calls`, `WEAVE-bounds`, `WEAVE-timeout`,
`WEAVE-error`, `WEAVE-key`, `WEAVE-fake`, `WEAVE-adapter`, `WEAVE-read`, `WEAVE-read-rest`,
`WEAVE-read-refuse`, `WEAVE-no-names`, `WEAVE-send-intent`, `WEAVE-send`, `WEAVE-send-words`,
`WEAVE-send-key`, `WEAVE-send-failed`,
`WEAVE-wait`, `WEAVE-record-outside`, `WEAVE-record-kept`, `WEAVE-ask-again`, `WEAVE-ask-tell`, `WEAVE-ask-backoff`,
`WEAVE-ask-trouble`, `WEAVE-ask-gone`, `WEAVE-ask-moving`, `WEAVE-rest-finished`,
`WEAVE-rest-failed`, `WEAVE-rest-returned`, `WEAVE-answer`, `WEAVE-answer-failed`,
`WEAVE-rest-forwarded`, `WEAVE-rest-none`, `WEAVE-rest-not-done`, `WEAVE-shown-as-text`,
`WEAVE-view`, `WEAVE-view-bounds`, `WEAVE-view-trouble`, `WEAVE-runs`, `WEAVE-runs-start`,
`WEAVE-runs-fault`, `WEAVE-runs-same-weave`, `WEAVE-pin`, `WEAVE-threading`,
`WEAVE-start`, `WEAVE-stop`, `WEAVE-stop-bound`, `WEAVE-stop-signal`, and `WEAVE-left`. Their tests are `WEAVE-tests`, `WEAVE-contract`,
`WEAVE-property`, `WEAVE-ask-test`, `WEAVE-rest-test`, `WEAVE-record-kept-test`, `WEAVE-stop-test`, `WEAVE-left-test`, `WEAVE-runs-test`, and
`WEAVE-tests-mutation`.
