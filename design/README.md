# Design

Thread Flow's design. This folder says what the system is shaped like and why. It does not define
required behaviour; `specs/` does.

## Read in this order

1. `architecture.md` — the shape of the system.
2. `data.md` — what is kept, who keeps it, and who calls a model.
3. `outcomes.md` — why states are the outcome, and why waiting is a first-class state.
4. `glossary.md` — the words the design depends on.
5. `policies/` — the standing constraints (security, data, models) that decisions and specs must satisfy.
6. `decisions/` — the choices behind the shape, one per file.
7. `seams/` — one contract per part (invariants, illegal states, failure classes, non-goals,
   checks), and the seams where two parts meet: the calls, the answers, and the authority.
8. `notes/` — dated proposals and reconciliations that are not decisions yet.
9. `../roadmap/0.0.0-first-slice.md` — what ships first.

## Status

Seed, 2026-11-27. The first refactor is built: the resource registry, provider profiles,
character templates and clones, the cast and its roles, the Settings screen, the email read path,
making a card from a thread, and the email write path up to saving a reply in a Maildir, reply matching, and
the waiting-on-external state, which is now the assignment's one wait. The assignment ledger is
built; artifacts, SMTP sending, and external agents are not built. The collaboration design,
drafted in `notes/`, is now decision: ADR 0008
(workspaces), refined by 0013 (practices import into a workspace) and 0014 (membership and policy
scope). Dispatch takes a strategy (0012), the dealer is the fourth role and reads the board without
writing (0018, and `seams/dealer.md`), a notification is the wrapper's act on a transition
(0020, and `seams/notify.md`), the 0.0.0 end-to-end proof is a gated tape (0015), a resource is a capability bundle with dispatch a match (0019),
a running weave is a resource whose records a card waits on (0021, and `seams/weaves.md`), and
`stol` is a pinned release, fetched and checked (0022).
`policies/security.md`, `policies/data.md` and `policies/models.md` (a person is read and asked by a
model, and code validates: slot filling and elicitation; no forms) are accepted standing constraints.

## Rules

- The architecture changes in place as the system changes.
- A decision is an ADR, numbered and append-only. A changed decision gets a new ADR that
  supersedes the old one; the old one stays.
- Design explains. Specs require. Roadmap schedules. Do not make one do another's job.
- A policy states a standing constraint. It is neither a decision nor a spec; a decision that changes one supersedes it, and a spec that breaks one is wrong.
- Every ADR names the parts it affects and the specs it expects to change.
- A diagram is text first. Prefer Mermaid; add a rendered image only when it carries something
  text cannot.
