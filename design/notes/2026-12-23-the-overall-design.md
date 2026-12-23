# The design, restated

Date 2026-12-23

The owner saved two design statements on the desktop, `tfdesign.txt` and `tfdesign2.txt`. They say
one design, and the second says it more tightly. This note states that design as one thing, in this
repository's own words, and names the decisions it needs. It follows the owner's answers of the same
date to the three points that the repository's accepted decisions did not already cover.

It resolves with `design/architecture.md` (the shape), `design/data.md` (the homes),
`design/glossary.md` (the words), and decisions 0031, 0032, 0034, 0036, 0037, and 0038.

## The shape

Rigor underneath, a calm surface. A strict engine enforces every stage and keeps the record, and the
person meets a conversation, a few commands, and the cards that need a decision. The person states an
outcome, and the run chooses its path at run time, never in advance (`design/outcomes.md`).

## The parts

- **The engine, `stol`.** A strict runtime kernel. It reads a declarative weave, holds the active
  records, runs one step for each state (a built-in call, a tool, or an HTTP request), and refuses a
  stage that the weave does not allow. `stol` is a pinned release (ADR 0022), and a weave is one file
  of weavecode.
- **The weave's versions, in git.** The app keeps each weave's definitions and its templates as
  plain text in a git repository of its own, so a person branches, diffs, and forks a weave without
  disturbing the work in flight.
- **The run history, in an analytical store.** Append-only events and the full trace of each state
  change, for debugging and audit, kept apart from the app's own store.
- **The app's record, polyglot.** One relational store (SQLite) holds the projects, the fork lineage,
  the conversations, the candidate runs, and a typed pointer to every promoted output, whether text,
  a binary, media, a URL, or an external receipt such as a sent message.
- **The host shell, Tauri over Rust.** It runs on the laptop, starts `stol`, reaches the local file
  system, catches each event, and pushes the change to the screens over IPC, and needs no web server.
- **The translation layer.** A model with structured output infers the intent. It authors a weave or
  forks one, checks the weave before a run, and turns a person's approval or critique into a state
  change.
- **The surface, React with few primitives.** It shows what needs a person, the conversation, the
  `/shorthand` commands, and a preview card built for the kind of output the weave declares.

## The life of a piece of work

1. **Ideate and weave.** The person describes a goal in plain words. An agent compiles a weave,
   checks the weave, commits it to the weave's git repository, and says what the weave allows.
2. **Run and triage.** Records move through their states in the background. The surface shows a card
   only when a person must decide or review.
3. **Fork and iterate.** The person critiques a run or types a shorthand command. The app forks the
   weave in git and replays the input record, so the new output arrives beside the old one.
4. **Promote to canon.** The person or a parent approves a candidate. The app locks its pointer in
   the store as canon, and runs the one irreversible side effect, such as a send.

## The words

The design's nouns are character, weave, card, knowledge, and adapter (ADR 0036). The owner adds two
more today, and the design now has seven. The first addition, **candidate**, is what a weave produces
at a terminal state, before a person accepts it. The second, **canon**, is the candidate a person
promoted, and the store holds its pointer. Each word needs a row in `design/glossary.md`, and the
pair changes the five nouns of ADR 0036, so that decision wants a successor.

## What the owner settled today

- **The app keeps a weave's git repository, in the app's own space.** A git repository under the
  app's data folder may hold a weave's definitions. The app never uses the repository that builds the
  app for a weave. This changes one consequence of ADR 0037, which says the app holds no weave of its
  own, and the distinction the owner draws is the app's data space against the app's source
  repository, so 0037 wants a successor that says which.
- **The run history store has no decision yet.** SQL, ClickHouse, or DuckDB, and the owner does not
  care yet. The design wants the store named before that work starts, and nothing else waits on it.
- **The app's record is polyglot.** A typed pointer names text, a binary, media, a URL, or an
  external receipt, and the store keeps one kind of pointer rather than one table for each.
- **Candidate and canon join the words.** The design takes these two even though its rule is "we do
  not have our own words", because no plain word carries the pair's meaning.

## The decisions this needs

- **An ADR that succeeds 0036** and names the design's nouns as seven.
- **An ADR that says where a weave's git repository lives**, or a successor to 0037. The distinction
  to hold is the app's data space against the app's source repository.
- **A decision on the weave output contract**, the terminal types a weave declares and the shape of
  their payloads. This is the one idea in the two files the design lacks today.
- **A decision on the telemetry store**, when a person wants it.
- **A decision on the polyglot pointer**, the kinds it names, and what each kind holds.

## Questions still open

- Does the app keep one git repository for all weaves, or one for each? A weave lives in its own
  repository (ADR 0037), which points at one for each.
- Does a replay become a card of its own, or a run of an existing card?
- Does a weave declare its terminal types, and in what shape?
- Does the layer table in the two files replace the parts table in `design/architecture.md`, or sit
  beside it?

## What this note does not settle

- It changes no decision and writes no spec. Each item in the list preceding wants its own decision
  before `design/architecture.md` carries this shape.
- It does not rewrite `design/architecture.md`, which still calls the app a dispatcher over resources
  and predates the five nouns.
