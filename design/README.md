# Design

Thread Flow's design. This folder says what the system is shaped like and why. It does not define
required behaviour; `specs/` does.

## Read in this order

1. `architecture.md` — the shape of the system.
2. `outcomes.md` — why states are the outcome, and why waiting is a first-class state.
3. `glossary.md` — the words the design depends on.
4. `decisions/` — the choices behind the shape, one per file.
5. `notes/` — dated proposals and reconciliations that are not decisions yet.
6. `../roadmap/0.0.0-first-slice.md` — what ships first.

## Status

Seed, 2026-11-27. The first refactor is built: the resource registry, provider profiles,
character templates and clones, the cast and its roles, the Settings screen, the email read path,
making a card from a thread, and the email write path up to Maildir sending, reply matching, and
the waiting-on-external state. The assignment ledger, artifacts, SMTP sending, and external
agents are not built. The collaboration design is drafted in `notes/`; the workspace decision is
ADR 0008.

## Rules

- The architecture changes in place as the system changes.
- A decision is an ADR, numbered and append-only. A changed decision gets a new ADR that
  supersedes the old one; the old one stays.
- Design explains. Specs require. Roadmap schedules. Do not make one do another's job.
- Every ADR names the parts it affects and the specs it expects to change.
- A diagram is text first. Prefer Mermaid; add a rendered image only when it carries something
  text cannot.
