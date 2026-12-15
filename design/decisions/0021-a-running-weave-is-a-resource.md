# 0021. A running weave is a resource; a card waits on a record

- Status: Accepted
- Date: 2026-12-14
- Affects: domain (the resource kinds), ports, service, protocol, server, testkit, screens
- Specs: `specs/11-weaves.md` (new); `specs/06-resources.md`; `specs/03-service.md`

## Context

A weave is one file of weavecode: the states a record can be in, and the ways out of each. The
`stol` binary runs it. A running weave holds its own records, serves them over HTTP, and serves
the weave as it was written. Since stol's decision 0048 a state may say `why`, one sentence on
what it is for, and `rests`, which says that a record held there has come to rest and how:
`finished`, `failed`, `returned`, or `forwarded`.

Thread Flow is to be the screen over weaves: the place a person sends work into one, and sees
what became of it. It must work with any weave, so it cannot know a weave by its states' names.

Thread Flow already has the pieces this needs. A resource is a record with a kind, and a mailbox
already holds the name of the variable its key is in, never the key (ADR 0006,
`policies/security.md`). Every outside thing is behind a port with a fake and one contract suite
(ADR 0009). An assignment already has one wait, and `WaitOn::Work` already names outside work to
ask about (`ASG-wait`).

The feature note, `notes/2026-12-14-weaves.md`, has the words and the items.

## Decision

**A weave is a resource.** As a resource in Thread Flow, a weave is one weave running: one
process of `stol`, one address, one token, its own records. `weave` is a new kind in the
registry. Its body holds the address and the name of the environment variable that holds the
token, as a mailbox's key is held. Testing a weave asks its health. Adding one reads its weave.
Thread Flow is tied to no one weave.

**One port, one adapter.** A running weave is behind one port, with a fake and one contract
suite that the fake and the adapter both pass (`design-port-for-volatile-dependency`,
`design-fake-and-contract-test-per-port`). The one adapter speaks HTTP, lives in the server, and
is wired at the composition root (`design-one-composition-root`). The port's calls are the ones a
running weave serves: its health, the weave as written, post a record (to the start or to a named
state) with an idempotency key, get one record, patch one record, and the records of one state.
Every list and every text has a stated largest size (`protocol-bounded-sizes`); a running weave
takes a body of at most 2 MiB, and the port states the same. Every call has a timeout. The port
has one error shape (`protocol-one-error-shape`).

**Reading a weave is a pure function.** From the weave as written it answers the start, each
state's `why` and `rests`, and so the states a record can rest in. It does no IO, so it has no
port (`design-no-port-for-stable-dependency`). Thread Flow's code knows the four kinds of rest
and never a state's name.

**A card is a place; a record lives in the weave.** A card sends its words down as one post and
keeps only the record's id. It then waits with the wait it already has, `WaitOn::Work`, naming
the record. There is no new card state and no copy of the record in persistence.

**While a card waits, Thread Flow reads that one record.** There is one read in flight for each
waiting card. The time between reads doubles up to a stated cap, and starts again from the first
when something changes (`runtime-exponential-backoff`, `runtime-one-request-in-flight`).

This **departs from `runtime-events-over-polling`**. That rule says to wait for a thing that can
tell, and a running weave can tell: an adapter named in its threading hears what it says. But
hearing means taking a request from the running weave, and Thread Flow takes no request from
outside today: its HTTP serves its own screens only. So the first version asks. The rule lets a
loop poll what cannot tell it, with the reason beside the loop; here the weave can tell and
Thread Flow cannot yet hear, and the reason stands beside the loop and in this ADR. The later
fix is for Thread Flow to be an adapter that hears: the threading names it, a `say` or the trace
reaches it, and it then gets the one record. Asking stays only as the catch for a lost message.

**What the card does follows the kind of rest, never the state's name.**

| `rests` | what the card does |
|---|---|
| `finished` | shows the result |
| `failed` | shows what went wrong, with the card's faults |
| `returned` | asks the person, with the record's reasons; the answer goes back as a patch |
| `forwarded` | says so; where it goes next is Thread Flow's to know, not the weave's |

A running weave tries the ways out of a record's state again after a patch, so a returned record
goes on when the person's answer opens one. A record that rests in a state that says no `rests`
is shown as it is: the state's name and the record's fields. The card treats it as finished. In
a weave that says no `rests` at all, a state with no way out is such a state.

**One screen shows one weave:** its states, each `why`, and the records in each.

**Thread Flow runs the weave it starts.** It builds `stol` at a pinned commit, writes the
threading, starts the weave, and stops it when it stops (`runtime-stop-stops-everything`).

**The first weave is the design loop, and it is data.** A statement goes through the angles, an
issue draft, and the checks, and comes back refused with reasons or as a work item. Nothing in
Thread Flow names its states.

## Consequences

- The registry gains a kind, and the Settings screen gains its rows and three operations: add,
  test, and remove a weave.
- `ports` gains one trait and its messages; `testkit` gains its fake; `server` gains the HTTP
  adapter, the code that builds and starts `stol`, and the loop that asks.
- `ASG-wait`'s `Work` case names a record beside a run, a build, and a script. The assignment's
  states and the card's states do not change.
- The token is held as every key is: the body names a variable, and the token is in no body,
  view, entry, log, trace, or export (`policies/security.md`).
- A weave's words reach a person's screen: a state's name, its `why`, and a record's fields.
  They are shown as text and bounded in size. They are never instructions to Thread Flow.
- A weave written before `why` and `rests` still works, with less said about it.
- Persistence holds no record. A card whose weave is gone, or whose record was deleted, has only
  an id to show, and says so.
- Thread Flow gains one loop that asks on a clock. Its rate and its cap are stated, and a test
  with a fake clock counts the reads.

## Alternatives considered

- **A notes file beside the weave, instead of `why` and `rests` in weavecode.** Rejected: a
  second file can disagree with the weave, a running weave would not serve it, and the weave's
  own checks would not read it. In weavecode, what a state is for travels with the state and is
  read from the running weave.
- **A tool for characters, instead of a port.** Rejected: sending a card down and waiting on its
  record is the service's work, not a model's choice. A tool would spend a model call to do what
  a function does, and the wait would live in a run instead of in the assignment.
- **Hardcoding the design loop's states.** Rejected: it ties Thread Flow to one weave, and a
  renamed state would break it without a failing check. The four kinds of rest are the whole
  contract, and the design loop is one weave among others.
- **Thread Flow taking events, instead of reading.** Not rejected; put off. It is what
  `runtime-events-over-polling` asks for. It needs Thread Flow to take a request from outside,
  with its own address, its own check of who sends, and its own spec. That is a change of its
  own, named above as the later fix.

## Open

- The exact shapes of the port's messages, beyond what a running weave's routes give.
- Which fields of a record a person's answer sets, and how a weave tells Thread Flow so.
  Settled with item T20 (`WEAVE-answer`): the patch sets two fields, the same for every weave,
  `answer` with the person's answer as text and `answered` with `true`. A weave does not tell
  Thread Flow anything: a weave meant to be used from Thread Flow reads those two fields.
- Where the design loop's weave is kept: shipped as data, or named by a pinned version.
- How two weaves are tied when one forwards a record.
- A cap on what a character's runs spend, which this feature does not add.
- Where the last reading of a record is kept across a restart. Today it is read again.
  Settled by ADR 0023 (`WEAVE-record-kept`): the reading of a record at rest is kept in
  persistence, one for each card, as a copy for showing.

## Amendment, 2026-12-14: which weaves Thread Flow runs

"Thread Flow runs the weave it starts" did not say which weaves those are. This settles it; the
requirements are `WEAVE-runs`, `WEAVE-runs-start`, `WEAVE-runs-fault`, and
`WEAVE-runs-same-weave`.

- **A weave says so itself.** A weave's body may hold `runs`: the weave's file, an absolute path
  on this device to a `.stol.json` file, and a port. A weave without `runs` is one somebody else
  started, as before. No second kind and no list beside the registry.
- **The address is derived.** A weave Thread Flow runs answers on loopback at its port. The
  Settings operation fills the address in, whatever was typed, where it could have refused an
  address that disagrees: one rule fewer for the person, and the kept body is still checked.
- **The root starts them, off its own start.** Once the adapter is wired, a thread of its own
  starts each such weave through the supervisor, and again after a Settings operation adds or
  removes one. A weave that does not start stops nothing: its fault is kept in memory and shown
  on its row, on its own screen, and by its test.
- **It checks that its own weave answered.** The SHA-256 a started weave's health answers is
  compared with the weave file's. When they differ, another process holds the port; the child is
  stopped and the fault says so.
- **A session that keeps a tape starts no weave.** It has no adapter to ask a health with.
- **The stop comes first.** At the server's stop the supervisor stops every process before the
  server ends, and a start still waiting gives up at once (`runtime-stop-stops-everything`).
