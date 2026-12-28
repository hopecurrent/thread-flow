# 0038. 0034's condition cannot open in practice

- Status Accepted
- Date 2026-12-22
- Amends the last consequence of 0034
- Affects the service's core, the spec of the service, and the plan in the tree note
- Specs `specs/03-service.md`, `specs/06-resources.md`

## Context

0034 orders the process out of the core and holds it there until one real run has gone through that
process end to end. In practice the decision contradicts itself, because the run it waits for is the
thing the move exists to make possible. The owner abandoned the pursuit of that run on 2026-12-22 and
turned to the app.

## Decision

The condition stands, and a weave's cases meet it. `stol test` runs a weave's cases in process,
starting no program and waiting for no clock, so a case states what a process does and proves it in
the same file. The process moves into the weave that carries it once that weave's cases state the four
decisions the core makes today. A live run stays worth having as how the app earns trust, and it stops
being a gate.

## Consequences

- Lane A and the spec lane may start now, and the tree plan's order loosens.
- A weave's cases carry the weight of a specification, so a process whose cases say nothing moves
  nowhere.

## Alternatives considered

- **Keep the condition and wait.** Rejected, because the gate has no trigger while the tree stays
  exactly as hard to move later as now.
