# 0039. Candidate and canon

- Status Accepted
- Date 2026-12-23
- Affects the weave output model, the glossary, the store, and the host executor
- Extends ADR 0036 with two nouns

## Context

The new design (2026-12-23) introduces typed output from weaves. A weave at a terminal state
produces a proposed artifact: a file patch, an email draft, or a media file, with a schema the weave
declares. The weave never writes irreversibly; it only proposes. The host decides whether the
proposal becomes authoritative, and only then runs any side effect. The current design has neither
the concept nor the words.

## Decision

A weave at a terminal state produces a **candidate**: a typed artifact proposal with its type and
schema declared by the weave. The host executor evaluates the candidate and, when the person
approves it, directly or through a character, a role, or the card maker, promotes it to **canon** by
locking its reference in the store and executing any irreversible side effect (writing to disk,
sending mail). A candidate carries no side effect; canon carries exactly the side effects the weave
declared for its terminal state.

These are two new nouns alongside the five of ADR 0036: character, weave, card, knowledge, adapter,
candidate, canon. A candidate is not a card, not a weave record, and not a knowledge artifact. It stays a proposal the weave produced, held by the host until a person acts on it.

## Consequences

- `design/glossary.md` gains rows for candidate and canon, and the noun count rises from five to
  seven.
- The weave output model moves from rests (`finished`, `failed`, `returned`, `forwarded`) to typed
  terminal states, each declaring which candidate type it produces. The rest concept stays; a failed
  weave produces no candidate.
- The host executor gains a promotion gate. Before any side effect, a candidate must earn promotion to
  canon. The store records the promotion alongside the pointer.
- Forking and replay become zero-friction: a person can branch any run, replay the input, and
  compare candidates without touching canon.
- A weave's own words declare its output types through stol's weavecode schema. The app stores the
  typed pointer; the schema lives with the weave.
- A candidate has no lifecycle of its own. A candidate that no one promotes simply sits where the
  run left it, in a card, or wherever it ended up. If a weave does not promote its own output, the
  person chooses each time, or not. The app parses nothing (ADR 0037); it stores the pointer and
  never reads the artifact to judge it.

## Alternatives considered

- **Keep the rest model and treat outputs as records only.** Rejected: the new design explicitly
  separates proposal from promotion, and a record alone carries no type guarantee and no side-effect
  gate. A weave that writes to disk at its terminal state cannot be safely forked or replayed.
- **Call them proposal/approved.** Rejected on the owner's word: candidate and canon carry the pair's
  meaning without ambiguity, and no plain word substitutes for the pair.
