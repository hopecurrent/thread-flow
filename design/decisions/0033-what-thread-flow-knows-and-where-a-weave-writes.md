# 0033. What Thread Flow knows, and where a weave's own words live

- Status: Accepted
- Date: 2026-12-21
- Affects: the app's design notes, the built-in weaves, the spec of weaves and of knowledge
- Specs: `specs/11-weaves.md`, `specs/10-knowledge.md` (`KB-builtin`), `specs/03-service.md`
  (`CHAR-*`, the `weaves` tool)

## Context

The owner, on 2026-12-21:

> all those notes belong in the weave. they are NOT thread-flow things. let's get it rite —
> thread flow knows about weaves. knows how to interface with them, load them, run them, all that.
> remote ones, local ones. it also knows about characters. that's because characters are what
> create the records, and also create weaves. characters do that through knowledge. knowledge
> about weaves — some built in, that's going to get updated with app updates. some specific to the
> user's weaves. that goes in the user knowledge side.

What the tree holds. A built-in weave has its own home: `weaves/<name>/`. For `design-loop` that
is its `Brewfile`, its `design-loop.stol.json`, `guidelines/guidelines.tsv`, its `leaves/`, its
`lib/`, its `prompts/`, and `mechanical/` — cue and vale running over the weave's own prose. The
app knows weaves through a port and a run (`crates/ports/src/weave.rs`, `crates/server/src/weave.rs`,
`weave_runs.rs`, `weave_check.rs`, `crates/service/src/weaves.rs`, `weave_list.rs`, `weave_view.rs`,
`weave_reading.rs`), and knows characters through `crates/service/src/characters.rs`, with the
`propose` tool by which a character proposes a weave. Knowledge is a portion behind a seam
(ADR 0032), with `KB-builtin` as the base over the program's own words.

What is wrong today: the app's design notes hold the design loop's own story — how it works, what
its steps are, what its checks are — in `design/notes/`. That is a weave's words in the app's book.

## Decision

1. **Thread Flow knows weaves.** How to load one, run one, interface with one, and where it runs —
   on this device or remote. That knowledge is the app's, and is not any weave's.
2. **Thread Flow knows characters**, because a character is what makes the records and what
   proposes a weave. That is the whole of why the app holds them.
3. **A character acts through knowledge**, not through anything the app hard-codes about a
   particular weave.
4. **A weave's own words live with the weave**, in its home (`weaves/<name>/`): what it does, its
   steps, its guidelines, its prompts, its checks. The app's design notes are for the app — its
   ports, its seams, its machinery — and never for a weave.
5. **Knowledge about weaves splits the way knowledge splits.** What ships with the program is built
   in and changes with an app update: `KB-builtin`, over the program's own words, which include the
   built-in weaves' own descriptions. What is true of a person's own weaves is theirs, and lives on
   the user knowledge side, where their folders and their bases already live.

## Consequences

- The app's notes about the design loop move into the weave's own home, and what stays in
  `design/notes/` is what is about the app: the recording, the story reader, the tape, the spine
  reader.
- A built-in weave's own prose becomes checkable by the weave's own mechanical leaves
  (`weaves/design-loop/mechanical/`), as its guidelines already are.
- `KB-builtin` gains the built-in weaves' own words, so a character asked how the design loop works
  finds it in the program's own words rather than in a note beside the code.
- Nothing here changes the weaves port, how a weave runs, or what a person's own weaves are. It
  decides where their words live.

## Alternatives considered

- **Keep a weave's notes in the app's design notes.** Rejected: it is what the owner is correcting.
  It makes the app's book describe a thing that ships separately and changes on its own.
- **Put a weave's words only on the user knowledge side.** Rejected: a built-in weave ships with the
  program, so its words must ship with the program too, and must be findable with no store at all —
  remembering that the app runs with the knowledge seam unwired (ADR 0032).
