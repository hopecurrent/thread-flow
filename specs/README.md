# Specs

This folder holds thread-flow's specs. The owner set these rules on Nov 14, 2026.

## What a spec is

A spec says what one thing is and does. Its reader wants to know that, and nothing about how
the spec came to be.

- **A spec specifies, and holds nothing else.** It has no question, no reason, no history, no
  status, and no date in its title.
- **A spec reads as if nothing came before it.** It never says what changed, what a session
  added, or what an earlier version did.
- **A spec defines every word it uses,** or links to the spec that defines it.
- **A spec changes in place.** git keeps its history.

Each spec has these sections, in this order: the reader, a summary, the words, the
requirements, what is not protected, and the tests. Requirements each have an id, name who
acts, and say MUST, MUST NOT, or SHOULD. RFC 2119 and RFC 8174 define those three words.

## What a report is

A report is a dated doc. It says what happened on a day: what the owner asked, what a session
did and why, what nobody has verified, and what waits for the owner. The reasons behind a spec's
requirements, and every question for the owner, go in a report.

## The specs

| spec | what it specifies | ids |
|---|---|---|
| [01-domain.md](01-domain.md) | a task across thread-flow: its states, moves, links, and entries, and persistence | `TASK-` |
| [02-cli.md](02-cli.md) | the command line that coding sessions run | `CLI-` |
| [03-service.md](03-service.md) | the service: its door, the intents and views, and its guarantees (the core keeps a card's memory and its running summary in its session, and no request reads them yet; a request built from blocks is not built) | `CORE-` |
| [04-server.md](04-server.md) | the server that hosts the service and serves the screens: command line, exit status, protocol, data folder, and log | `PROG-`, `LOG-` |
| [05-inference.md](05-inference.md) | the part that calls a model host: the call, the turn, the reason a call failed, and the profile of a host | `INF-` |
| [06-resources.md](06-resources.md) | resources, provider profiles, character templates and specs, the cast, roles, and the Settings screen | `RES-`, `PROV-`, `CHAR-`, `CAST-`, `SET-`, `BOOT-` |
| [07-channels.md](07-channels.md) | email as the first channel: mailbox accounts, the mail port, normalized threads and messages, and the Inbox | `MAIL-` |
| [09-practice.md](09-practice.md) | a practice and its routines: the model, the expansion into cards, import, clone, and the shipped forge | `PRAC-` |
| [10-knowledge.md](10-knowledge.md) | knowledge bases: an indexed, rebuildable reading surface over one or more folders (the index is not built) | `KB-` |
| [11-weaves.md](11-weaves.md) | weaves: the weave resource, the port to a running weave, reading a weave, and the card's wait on a weave's record | `WEAVE-` |
| [12-walk-through.md](12-walk-through.md) | the walk-through: the weave that asks a person for a job's facts one question at a time, its one command, the jobs, the forms, the candidates, and the small model's part | `WALK-` |
| [13-model-door.md](13-model-door.md) | the one part that asks a model provider anything: small jobs, a run's turns, and the named refusals | `DOOR-` |

## Where this departs from the org's rules

The org's rules ask every doc for a status at its top, and for its questions to the owner at
its end (`W-status`, `W-dated-doc`). A spec here has neither. A report has both.
