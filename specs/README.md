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
| [01-tasks.md](01-tasks.md) | a task across thread-flow: its states, moves, links, and entries, and the store | `TASK-` |
| [02-command-line-program.md](02-command-line-program.md) | the command-line program that coding sessions run | `CLI-` |
| [03-the-core.md](03-the-core.md) | the core: its door, the intents and views, and its guarantees | `CORE-` |
| [04-the-program.md](04-the-program.md) | the program that wires the core and runs it: command line, exit status, core protocol, data folder, and log | `PROG-`, `LOG-` |
| [05-inference-providers.md](05-inference-providers.md) | the crate that calls a model host: the call, the turn, the reason a call failed, and the profile of a host | `INF-` |
| [06-resources.md](06-resources.md) | resources, provider profiles, character templates and specs, the cast, roles, and the Settings screen | `RES-`, `PROV-`, `CHAR-`, `CAST-`, `SET-`, `BOOT-` |
| [07-channels.md](07-channels.md) | email as the first channel: mailbox accounts, the mail port, normalized threads and messages, and the Inbox | `MAIL-` |

## Where this departs from the org's rules

The org's rules ask every doc for a status at its top, and for its questions to the owner at
its end (`W-status`, `W-dated-doc`). A spec here has neither. A report has both.
