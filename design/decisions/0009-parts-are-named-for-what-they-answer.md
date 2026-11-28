# 0009. Parts are named for what they answer

- Status: Accepted
- Date: 2026-11-27
- Affects: domain, persistence, ports, service, channels, inference, protocol, server, cli, testkit, screens, shell
- Specs: `specs/01-tasks.md`, `specs/02-command-line-program.md`, `specs/03-the-core.md`, `specs/04-the-program.md`, `specs/05-inference-providers.md`, `specs/06-resources.md`, `specs/07-channels.md`

## Context

Three of the seven parts are named by position or by file kind, and each holds several jobs.
`tasks` holds the task model, the persistence layer, the session CLI, the served views, and a page
renderer. `core` holds the records, the rules, the ports, the mail adapter, and the test fakes.
`program` names a category of file rather than a thing, and its binary is already called the hub.

A name that answers no question cannot make a wrong dependency sound wrong. "Persistence depends on
the program" reads as plausible; the same edge under good names reads as absurd. Naming is
therefore part of the architecture.

The code is one week old and the specs are the expensive asset. One vocabulary now costs a day of
mechanical edits. Two vocabularies cost every reader, forever.

## Decision

A part is named for the question it answers. One part is one reason to change. A binary is named
for the process it runs. Composition is a function, never a part. There is one vocabulary: a
concept and the crate that implements it share a word, and no synonyms are kept.

| question | part | holds |
|---|---|---|
| What are the records, and what must always be true of them? | `domain` | task, entry, need, commitment, derived, graph, resource, run, spend, usage, card, character, role, cast, and their invariants. No IO. |
| What does the inside need from the outside? | `ports` | one trait per outside thing: store, mail, model, clock, ids, files. No implementations. |
| How are records kept, and how does an old shape come forward? | `persistence` | the store port's two implementations, memory and SQLite, and `shape` for schema and migrations. |
| What does the system do? | `service` | intents, views, `dispatch`, `attention`, `runs`, `drafts`, `calls`, `doers`, `scripts`, `permissions`, `search`. |
| How does a channel become threads and messages? | `channels` | email: mailbox accounts, IMAP, maildir, reply matching. |
| How does one call become one turn? | `inference` | wire, profiles, catalogue, the reason a call failed. |
| What do the screens and the server agree on? | `protocol` | intents down, views up, events that say a view changed. The only part that generates TypeScript. |
| How does it run, and what serves the screens? | `server` | hosting the service, the data folder, the log, HTTP, the page, and the served screens. |
| How does a coding session drive it? | `cli` | the command line, its order and its exit status. |
| How do the tests see the world? | `testkit` | fakes, scenario, tape, dump. A dev-dependency; never in the shipped binary. |
| What is the undertaking's self-description? | `rubric` | pillars, rules, roles, signals, schema, catalogue. |
| What does the person see? | `screens` | TypeScript screens, generated types from `protocol`. |
| What holds the device? | `shell` | the Tauri shell. |

Composition lives in `server/src/main.rs` and `server/src/wiring.rs`. There is no part called
program, and no part called core.

`dispatch` is a module in `service`. It becomes a part when it becomes a frozen kernel with its own
seam contract, and not before; the product's central value is a reason to give it a contract, not a
reason to give it a crate.

## The two vocabularies this retires

| on the left, everywhere in the tree | from now on |
|---|---|
| the store | persistence |
| the hub | the server |
| the core | the service |
| the program | the server, or `wiring` inside it |
| tasks (the part) | the domain |
| composition root, composition hub | wiring, and only in `server` |

`persistence` is chosen over `storage` because one vocabulary forbids synonyms, and storage reads as
capacity, which the plan and billing already mean. `server` is chosen over `node` because the
process serves the screens and hosting is not its distinguishing job.

## Spec paths

| today | from now on |
|---|---|
| `specs/01-tasks.md` | `specs/01-domain.md` |
| `specs/02-command-line-program.md` | `specs/02-cli.md` |
| `specs/03-the-core.md` | `specs/03-service.md` |
| `specs/04-the-program.md` | `specs/04-server.md` |
| `specs/05-inference-providers.md` | `specs/05-inference.md` |
| `specs/06-resources.md` | unchanged |
| `specs/07-channels.md` | unchanged |

Requirement ids do not change. `RES-store` keeps its name and its meaning; only the prose around it
says persistence.

## Consequences

- Specs, `design/architecture.md`, `design/README.md`, `README.md`, and `USING.md` change in place,
  as the spec rules allow. About 80 mentions of the store, 43 of the hub, and every mention of the
  core and the program.
- ADRs 0001 to 0008 are append-only and keep their words. This ADR is the thesaurus: `core` there
  means the service, `program` means the server, and `store` means persistence.
- The gate needs that thesaurus. Both the design audit and the principal read an alias table, kept
  in this ADR and copied into each tool's profile, so an old word and a new word match the same
  area.
- The store stops being reachable from everything that needs a record, because SQLite lives in
  `persistence` and the trait lives in `ports`.
- The domain has no IO, so it can be property-tested and model-checked without a fake.
- A shipped binary stops carrying test scenery, because `testkit` is a dev-dependency.
- A forbidden dependency becomes a build error, which is cheaper than any test.

## Alternatives considered

- Keep the names, split later. Rejected: every new spec and ADR cites a part, so the cost grows
  with each one, and the code is a week old now.
- Rename only `program`. Rejected: the core still answers no question, and `tasks` still holds four
  jobs.
- `dispatch` as a part, because it is the product's central value. Rejected for now: it is a
  question inside the service, and promoting it early would give the service's other rules no home.
  It becomes a part when it earns a contract.
- `storage` as the word. Rejected: one vocabulary forbids synonyms, and capacity is already spoken
  for.
- One part per module. Rejected: it multiplies contract surface, and interfaces are where errors
  migrate.
- Hexagonal vocabulary: domain, ports, application, adapters. Rejected: the product's own words —
  task, thread, cast, run — are better, and the parts should answer in those words.
