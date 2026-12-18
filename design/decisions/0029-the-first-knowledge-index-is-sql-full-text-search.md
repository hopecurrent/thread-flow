# 0029. The first knowledge index is SQL full-text search

- Status: Accepted
- Date: 2026-12-18
- Affects: `crates/persistence` (the index's adapter), `crates/ports` (the `Knowledge` port it
  answers), `crates/service` (a run's requests, later), the screens' and characters' own words
- Spec: `specs/10-knowledge.md`

## Context

A character knows only what its request holds: its prompt, the thread, and the task. It cannot
look anything up. The knowledge seam is specified (`specs/10-knowledge.md`): a port, `Knowledge`,
with three calls and a fake for tests. No index is built, so nothing answers it.

The owner's words:

- "characters should have access to more than this, via RAG"
- "let's try starting a database. not one with embeddings and everything just sql for now"
- "the extra model call is background work. after a user types, but not necessarily before the
  answer comes back"
- "that is a 'big old function', it's the character's working memory. and it interacts with
  prompt caching a great deal"
- "long term project really"

So this is the first step of a long piece of work. This decision says what is built first, and the
shape the later steps keep to, without building them.

## Decision

What is decided now:

1. **The first index is SQLite's full-text search, FTS5,** in one file under the data folder. It
   answers the `Knowledge` port's three calls. `crates/persistence` keeps it, as the program
   already keeps its store in SQLite there.
2. **It calls no model and spends nothing.** It is the spec's lexical index (`KB-index-kind`).
3. **It is a rebuildable view, never the home of a fact** (`KB-derived`, `KB-authority`). The
   covered folders are the home. Deleting the file loses no work.
4. **The product's own words ship with the program,** laid out as a folder, and a knowledge base
   shipped with Thread Flow covers that folder. A character can then find what the product says
   about itself the same way it finds anything else.
5. **A hit stays a pointer:** folder, revision, path, and lines (`KB-hit`). What a request holds
   is the passage the hit points at, read from the folder at that revision.

What is decided about the shape to come, without building it:

6. **A run's working memory has two ways in.**
   - A model call that writes queries. It starts when the person speaks, and the answer does not
     wait for it. What it finds serves the turns after.
   - A read-only tool a character calls itself, which searches and reads passages.
7. **What is retrieved goes late in a request,** after everything that stays the same from one
   request to the next. The stable beginning of a request stays byte for byte the same, so a
   provider's prompt cache holds it.

## Not decided

- **Embeddings.** An embedding index may later answer the same three calls with the same hit shape
  (`KB-index-kind`). Not now.
- **What working memory keeps between turns, and for how long.**
- **How retrieved text is budgeted** against a small local model's context.
- **Whose working memory it is:** a character's, a card's, or a person's.

## Refused

- **An embedding index first.** It needs a model call for every chunk, a store for vectors, and
  spend, before anything is known about what a character asks. The owner asked for plain SQL
  first.
- **A search engine as a library of its own.** SQLite is already in the program and FTS5 comes with
  it. A second engine is a second thing to build for every system.
- **Retrieved text at the start of a request.** It changes on every turn, so nothing after it would
  stay in a provider's prompt cache.

## Consequences

- The Summary of `specs/10-knowledge.md` ("No index is built") changes in the commit that lands
  the adapter, not before.
- A rebuild reads every covered folder again. For the product's own words that is small. For a
  large codebase it may be slow, and the index says it is stale meanwhile (`KB-stale`).
- FTS5 ranks by words, not meaning. A query that uses other words than the text finds nothing. The model
  call that writes queries is where that is made up for, later.
- The order of a request becomes a rule a run keeps: stable parts first, retrieved passages last.
  A change that moves a passage earlier costs every later request its cache.
