# 0034. The app owns the abilities and the records; a weave owns a process

- Status: Accepted
- Date: 2026-12-21
- Affects: the service's core, the spec of the service, and the spec of folders, gates and merges
- Specs: `specs/03-service.md` (`FOLD-*`, `GATE-*`, `MERGE-*`, `RUN-*`), `specs/11-weaves.md`,
  `specs/06-resources.md`

## Context

The owner, on 2026-12-21:

> i guess, going forward, this means a refactor. i think

What the refactor is follows from what was already decided:
- a card is not tied to a tree, and the card's own fields hold no tree at all (`Task` in
  `crates/domain/src/task.rs`);
- a weave's own words live with the weave (ADR 0033), and Thread Flow knows weaves and characters,
  while a character acts through knowledge (ADR 0032);
- and a run that may change a file opens a **place**, and the accept lands by **merging** — both
  through the tree the run works in (`design/notes/2026-12-21-the-run-needs-a-place.md`).

Where that leaves the tree today. The app already owns its abilities, as ports:
`Clock`, `Files`, `Source`, `Runner`, `ModelHost`, `DoerSource`, `Folder`, `Store`, `Weave`,
`Knowledge`, `Mail`, `Notify`, `Host`. And the *process* is baked into the core, in four functions.
**Every one of them goes — none of them stays:**

```
Core::start_with         core.rs:3859  may this run change a file at all?   -> the process decides
Core::open_place         core.rs:3777  open a place on a branch            -> the process decides;
                                                                            the Folder port does it
Core::folder_for         core.rs:3734  which tree this run works in        -> the process decides.
                                                                            This is a policy, and the
                                                                            core has no business
                                                                            holding one
Core::land_through_merge core.rs:1214  the person's accept is a merge      -> the process carries it;
                                                                            the port merges
```

The last of those needs care rather than deletion, because the *refusal* it implies is the app's:
an accept with no fresh green gate for that sha must be refused, and `GATE-fresh` says so today.
The rule that makes an accept mean something stays in the app; the merge it authorises is the
`Folder` port's ability, invoked by the process.

## Decision

1. **The app owns the abilities** — the ports above — **and the records**: the store, the log, the
   tape, and the entries that say what happened. It owns nothing about a particular way of working.
2. **The app's domain holds no notion of a tree at all.** Not a resource kind, not a field of an
   entry, not a term in what a card cites. A tree is not one of the things a person adds to
   Thread Flow, and no entry says which tree a run worked in. So, concretely, these go:
   `Kind::Folder` in `crates/domain/src/resource.rs`; the `folder` field of `Gate` and of `Merge` in
   `crates/domain/src/entry.rs`; `RequiredKind::Folder` in `crates/domain/src/practice.rs`; and the
   `FOLD-*` family in the spec of the service. Where a run worked is the *process's* business,
   written in its own record's fields — which the app stores and a person can read, without the app
   having a field, a kind or a word for it.
3. **A tree may exist as implementation, and only there.** The app may keep a working directory of
   its own for temporary files, and it may offer a process the ability to work on a tree it was
   given. That is plumbing: named for what it does, never a term in the domain, and never something
   a card, a commitment or an entry refers to.
4. **A weave owns a process.** Any process, including the one that changes code: opening a place,
   committing, pushing, running the gate, merging.
5. **Therefore the core does not decide** whether a run may change a file, where its place is, or
   that an accept is a merge — and it does not look a tree up, because it holds no list of them.
   The process that decides those things is a weave, and its states and their `why`s are its own
   words (ADR 0033).
6. **The app keeps what it takes to run a weave and read its record**: the weave seam, the record's
   shape, the wait, the rest, and the entry it makes. That is all it needs to be useful to a weave
   and honest to a person.
7. **The accept's guarantee is preserved, not weakened.** Today `MERGE-once` with `GATE-fresh` makes
   an accept mean *one merge, of exactly the sha whose gate was freshly green*. Wherever the process
   lives, the app must still refuse an accept whose evidence is absent, red, or for another sha. How
   that is expressed once the app has no tree to ask about is the first thing to design here, and it
   must be proved by the tests that hold it today.

## Consequences

- The spec's `FOLD-*` (fourteen ids), `GATE-run`, `GATE-fresh`, `MERGE-once`, `MERGE-conflict` and
  `MERGE-after` describe a process, and move to the weave that carries it. The app's spec keeps the
  ports' contracts, and what running a weave and reading a record mean.
- The `Folder` port stays where it is. The *ability* to work on a tree — open, commit, push, merge,
  forget, head, diff — is the app's. The decision to is not.
- **The core keeps no notion of a tree.** It provides the ability (`Folder`) and holds the record of
  the tree a person added. Nothing in it chooses one, looks one up, or knows which tree a run worked
  in. `folder_for`'s policy — which tree, when a person has added more than one — belongs to the
  process, and the record of where a run worked belongs to the entry it made, as it does now.
- The app runs with no such weave at all: it tracks cards, characters and records, and work that
  changes files has nowhere to happen until a weave that does it is loaded. That is the same
  property the knowledge seam has (ADR 0032), and it is a feature.
- **One place needs a decision rather than a deletion.** `Evidence` in `crates/domain/src/evidence.rs`
  cites `folder/path@rev:lines` — a pointer with a path and a revision, which is exactly the shape the
  knowledge seam's `Hit` uses. A card citing where a claim comes from is not the work sense of a tree;
  it is the corpus sense, and the owner has said that sense belongs to knowledge (ADR 0032). So
  evidence either takes knowledge's pointer shape, or keeps a pointer named for what it holds — a
  path, a revision and lines — with no tree in the name. Not settled here; settled when the process
  moves, because that is what writes it.
- **Not before a working example.** The process moves *after* one real run has gone through it end
  to end (tasks B1 and B3 in `2026-12-21-what-to-build-first.md`), because a process moved before it
  can run has no specification and no test.

## Alternatives considered

- **Keep the process in the core and let weaves be extra.** Rejected: it is what the owner is
  correcting, and it makes every process the app might carry a change to the app.
- **Rewrite the core as a general state machine with no notion of work at all, in one go.** Rejected
  for now: too much at once, and the ports above are already the boundary. Move one process first and
  let the second move teach what the general shape should be.
- **Leave the ability to work on a tree out of the app too.** Rejected: an ability is not a process.
  A weave must still be able to ask for a place, a commit and a merge; the app is what provides them.
