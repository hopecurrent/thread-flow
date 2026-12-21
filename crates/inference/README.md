# The microspec

The wire to a model host, in one crate, apart from thread-flow's rules. One call in and one turn
out; the reason a call failed, as a kind; the usage the host stated; and a profile for each host as
data.

## The closed set

The wire is OpenAI's chat completions, and OpenRouter's typed decisions beside it. A profile states
only what those wires leave open:

| the field | what it states |
|---|---|
| `name` | the word a call uses to reach the host |
| `base_url` | where the host is |
| `api` | which wire it speaks: chat completions, or typed decisions |
| `models` | the model ids it serves |
| `quirks.streams` | whether it streams |
| `quirks.temperature` | whether it takes one |
| `quirks.json_schema` | whether it takes a schema for the answer |
| `quirks.preferences` | whether it takes the serving preferences, as OpenRouter does |

A host that departs in some other way gets a file of its own under `profiles/`, and the base stays
small. That is the lesson from the agent framework's base class: it holds 20+ fields and every host
inherits the lot.

## Where the socket lives

The crate takes a [`Wire`], so the transport that actually posts belongs to the program, over the one
client it already logs. The crate still opens no socket of its own, and a test still hands in a
recording.

## What this crate must not know

The store, the card, the character, the money, the thread, the session, the word thread-flow, and
any policy. ZDR, the class of the data, and the approval for code arrive as fields of the call. The
crate obeys a field and decides nothing.

## How the work splits

The crate splits for more than one session at a time. Land the files in this order, and each
session then owns one file:

| step | the file | what it holds | can run beside |
|---|---|---|---|
| 1 | `src/call.rs`, `src/failed.rs`, `src/profile.rs`, `src/port.rs`, `src/fake.rs` | the shape: call, turn, reasons, profile, port, fake | nothing; the shape comes first |
| 2 | `src/wire/chat.rs` | the chat completions adapter over one HTTP client | 3, 4, 5 |
| 3 | `src/profiles/*.json` | one file for each real host | 2, 4, 5 |
| 4 | `src/wire/failure.rs` | the status and the body turned into a reason | 2, 3, 5 |
| 5 | `src/wire/usage.rs` | the reply's usage, cost, and serving host read out | 2, 3, 4 |
| 6 | `tests/contract.rs` | the contract, once the first adapter lands | anything after 2 |
| 7 | `tests/recordings/*.json` | one recorded reply for each host | 2, 3, 4, 5 |

Rules that keep the sessions apart:

- One session touches `Cargo.toml`, `src/lib.rs`, and `tests/contract.rs` in a window. The shape
  lands them once; the others add files and leave those alone.
- A module declares itself in `src/lib.rs` when its file lands, so nothing else edits that line.
- A test that needs a host reads a recording; no test reaches a network.
