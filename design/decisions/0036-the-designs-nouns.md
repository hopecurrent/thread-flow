# 0036. The design's nouns: weave, character, card, knowledge, adapter

- Status: Accepted
- Date: 2026-12-21
- Affects: the domain, the specs, the glossary, the seam list
- Specs: `specs/03-service.md`, `specs/06-resources.md`, `specs/10-knowledge.md`,
  `specs/11-weaves.md`

## Context

The owner, on 2026-12-21:

> i want to update the design with the new breakdown - weave, character, card, knowledge, adapters
> (or adapters are in weaves). i think adapters are in threadflow for sanity... at least some like
> notifications on the system.

And, earlier the same day: "threadflow is about characters, weaves, and knowledge"; "there's no
longer any such thing as a 'Code card'. weaves that do code, hell yeah."; "provider subset of
character. mail subset of weaves or adapters, potentially having mail and other i/o something
threadflow can do"; "uh, yeah, threadflow knows about cards too."

What the tree holds. The resource kinds are six — `Provider`, `Character`, `Mailbox`, `Folder`,
`Knowledge`, `Weave`. And `crates/ports/src/lib.rs` describes itself as "what the inside needs from
the outside, and nothing more: one trait per outside thing", with each part named for what it
answers (ADR 0009). So the app's adapters already exist as a crate; what is missing is the word, and
a cleanup of what is in it.

## Decision

**Thread Flow's nouns are five.** Everything the app is about is one of these, or is part of one.

1. **Character** — what does the work. A **provider is part of a character**, not a noun of its own:
   a character runs on a model, and which model is its setting.
2. **Weave** — a process, loaded, run and interfaced with wherever it runs, on this device or remote
   (ADR 0033). Most integration lives here: a weave that sends mail, answers a webhook, watches
   something, or changes code.
3. **Card** — the ledger: what is asked, who promised, what moves each state allows, what timers run,
   whose turn it is. And the place a person weaves processes together — a card may be a temporary
   arrangement of other cards and weaves (ADR 0035: undesigned, and not a practice).
4. **Knowledge** — what a character knows, behind one seam, with the app holding no store of its own
   (ADR 0032).
5. **Adapter** — how Thread Flow reaches something outside itself. `crates/ports` is exactly this,
   and ADR 0009 already requires an adapter to be named for what it answers.

**Some adapters are the app's, for sanity.** A system notification must come from the app, because
the app is the thing on the machine; so must the files it opens, the clock it reads and the programs
it runs. These are the ones every weave would otherwise re-implement badly, or could not implement
at all: **`Notify`, `Files`, `Runner`, `Clock`**, mail, persistence, and the one that answers for a
versioned place.

**The rest belong to a weave.** An integration specific to a service — an API, a webhook, a
protocol — is the business of the weave that uses it, not of the app.

And the words that go with this:

- **A provider is not a noun.** It is part of a character.
- **Mail is not a noun.** It is an adapter, or a weave.
- **A tree is not a noun** (ADR 0034), and neither is a **practice** (ADR 0035).
- **"Code card" is not a word.** Weaves do code.

## Consequences

- The resource kinds fall from six to what the nouns need: **Character, Weave, Knowledge**, and the
  adapters a person configures. `Provider` becomes a character's setting rather than a kind; `Folder`
  leaves (ADR 0034); `Mailbox` becomes an adapter's configuration rather than a thing of its own.
- **One adapter has four names and gets one.** `crates/ports/src/folder.rs` is exported as `folder`,
  `forge`, `folders` and `places`, and hands out `Place`, `Head`, `Sha`, `Merge`, `Committed` and
  `Cursor`. It answers for a versioned place; that is one outside thing, and it should carry one
  name. Which name is a separate decision, and it is worth making with ADR 0034 in hand, since the
  domain stops having a tree while the ability stays.
- The glossary gains these five as its nouns. Its pre-card rows — `workspace`, `workspace registry`,
  `channel`, `channel account`, `channel port`, `email adapter`, `thread`, `message`, `attachment`,
  `practice`, `routine`, `dispatcher`, `intake` — describe a design that is not this one. They are
  marked here rather than deleted, and purged as their own change.
- The seam list becomes: **`Weave`**, **`Knowledge`**, **`Store`**, and the adapters (`Notify`,
  `Mail`, `Files`, `Runner`, `Clock`, the model host, doer sources, and the place adapter). `Folder`
  as a noun leaves; the ability stays under its one name.

## Alternatives considered

- **Keep six resource kinds and treat the nouns as a layer above them.** Rejected: two vocabularies
  for the same things is what produced today's confusion, where one word meant a resource, a work
  target and an evidence pointer at once.
- **Put every adapter in a weave.** Rejected on the owner's word: a system notification has to come
  from the app, and some I/O the app must do itself for sanity rather than make every weave repeat.
- **Treat an adapter as a noun only where it is the app's.** Rejected as too fine a line to hold: an
  adapter is Thread Flow reaching outside itself, and *whose* it is is a placement, not a meaning.
