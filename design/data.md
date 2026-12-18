# Data: what is kept, who keeps it, and who calls a model

For whoever changes Thread Flow, `stol`, or a weave Thread Flow runs. It says where each fact
lives and which one part writes it. The choice and the options refused are in
`decisions/0024-one-home-for-each-fact-one-door-to-a-model.md`.

## The rule

Each fact has one home and one writer (Single Writer). Everyone else reads it, or is told about
it. A file made so that two programs can pass a fact between them is a sign that the fact has no
home.

## The homes

| fact | home | writer | kept until |
|---|---|---|---|
| A piece of work in a weave: the statement, the angles, the issue, each check's verdict and reasons, the result of CI | the **record** | `stol` | the record is deleted |
| What the person sees and said: cards, entries, waits, the last reading of a record | Thread Flow's store | Thread Flow | the card is removed |
| Which weave a card goes through before its doer starts | Thread Flow's store, one setting a card | the card maker, through the service | the card is removed |
| Which weaves and folders there are | Thread Flow's store (resources) | Thread Flow | the person removes it |
| A weave's settings: each name, and the text typed for it or the name of the secret it takes | Thread Flow's store, in the weave's resource | the person, through Settings | the person removes it or the weave |
| What each model call cost: when, for whom, the model, tokens in and out, dollars, how it ended | Thread Flow's store, one row a call | the model door | 90 days, then one total a day |
| The key for a model provider | the device's keychain | the person, through the app's own field | the person removes it |
| Code and documents | the folder's git repository | whoever commits | git's own rules |
| Thread Flow's own words: its readme, guide, glossary, and weavecode reference | the program, which lays a copy out in a folder under the data folder | the release | the program changes |
| The knowledge base over Thread Flow's own words | the program's registry, never the store | the release | the program changes |
| A card's running summary: what the person wants, what they decided, what the character did, what stays open, the facts the turns established, and the last message it covers (`RUN-summary`) | the card's session file, one entry each time a job makes it | the core, from the answer of the small job that makes it | the person removes the card; a person who forgets the card's memory hides it, and the next turn makes it again from the session |
| A card's memory: one entry for each passage its runs found, with its layer, pointer, what found it, the query, and the turn, never the passage's text (`RUN-memory-card`) | the card's session file | the core | the person removes the card; at most 50 a card, the oldest out first; a person who forgets it hides it from every later request |
| The knowledge index, which holds the passages of each covered folder and the revision it stands on for each | `knowledge/index.sqlite` in the data folder, derived from the folders | the index run, in the background after a start | deleted; a rebuild makes it again |

A fact has one written form too. A tape writes an entry in the form the domain gives it
(`seams/domain.md`, invariant 10), the same on every system; the store keeps it in its own
columns (`seams/persistence.md`). Both write a time as seconds and nanoseconds since 1970.

A weave's command keeps nothing of its own. It is handed the record, prints the record, and ends.
What it learns goes into the record.

## The model door

One part of Thread Flow speaks to model providers (Gateway). Characters, the walk-through and the
commands of every weave Thread Flow runs all go through it.

- **The caller sends** what the job is: the character whose model it asks (the run's own,
  unless the job names another), the fixed instructions, the input, the shape of the answer, and
  the caps. It holds no key and sees no address.
- **The door does** everything that is the same for every call: the provider's profile, the
  key, reasoning off, the request's order (fixed instructions first, the person's words last, so
  the provider can reuse the repeated start), time limit, retry after the wait the provider asks
  for, the price guard, the daily limit, and the cost row.
- **The caller gets** the answer in its shape, or one of a few named refusals (over the daily
  limit, the provider is busy until a time, no key, the answer did not have the shape). The caller
  validates the value: the door knows shapes, not meanings.

Prompts stay with the job they belong to and know nothing of each other.

A weave's command reaches the door over loopback, with a token made for that run of that weave.
The token opens the door and nothing else. The key never enters a command's environment, a
record, a prompt, or a log.

Until the keychain field and this door for weaves exist, the key is in the file `env` in the data
folder, which the person writes, and a weave's commands receive it in their environment only when
one of the weave's settings takes it as a secret (`WEAVE-start-env`).

## How Thread Flow hears a weave

`stol` tells its adapters what happens to a record (Observer), and an adapter may be an address.
Thread Flow writes the threading of each weave it runs, so it names itself there. The event says
which record moved; Thread Flow then reads that record once. It also reads each waited-for record
once when it starts and once when a weave is started again, for what it missed while either was
away. It does not ask on a timer.

Thread Flow runs every weave it knows: a weave is a file on this device. A weave somebody else
runs at an address is not supported.

## A result from outside

A result that arrives later, such as CI's, is patched onto the record that waits for it. The
waiting state has no command and no timer. A new record starts with no result, so an old one can
never be read as its own.

## What crosses a boundary

| from → to | what | how |
|---|---|---|
| Thread Flow → `stol` | post, patch, read a record | HTTP on loopback, the weave's token |
| `stol` → Thread Flow | a record moved | an adapter's address on loopback, the weave's token |
| a weave's command → the model door | one job | HTTP on loopback, the weave's token |
| the model door → a provider | one request | the provider's documented HTTP |
