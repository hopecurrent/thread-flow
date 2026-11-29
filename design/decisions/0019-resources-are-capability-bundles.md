# 0019. Resources are capability bundles; dispatch is a match

- Status: Accepted
- Date: 2026-11-29
- Affects: domain (the resource records), service (dispatch), protocol (the roster view), screens
- Specs: `specs/01-domain.md`, `specs/03-service.md`, `specs/06-resources.md`

## Context

The forge epic adds execution resources — a model host, an agent, a container, a
warm machine, a Mac — and a dispatcher that chooses among them. The tempting
model is a tier ladder: compute, then agent, then container, then VM. It is
wrong in two ways.

First, it puts a **workload** on the same axis as a **substrate**. An agent is a
model, tools, and a workspace; the workspace runs on a container or a machine.
A ladder that says "escalate from agent to container" cannot express an agent
*on* a container, which is the normal case.

Second, a ladder bakes one situation's cost ordering into the schema. A
container is cheaper than a warm VM for a ten-minute edit and more expensive
than one for a thirty-minute mutation run. The ordering is a result, not a kind.

Dispatch already exists as a decision: ADR 0012 chooses a resource with a
strategy and records the reason, and ADR 0003 and 0014 make the assignment a
record. What is missing is the vocabulary for *what a card needs* and *what a
resource has*.

## Decision

A **resource** is a capability bundle:

- `has`: the capabilities it provides (`model`, `shell`, `git-write`, `rust`,
  `macos`, `cores-8`, `disk-20g`, `network`, `check`, …);
- **capacity**: cores, memory, disk, and the longest run it allows;
- **availability** and **lifetime**: ephemeral, warm, or always on;
- **cost**: per use, per second, or per month;
- **setup**: cold start or warm;
- **trust**: what it may touch, and which token it holds.

A **card** states **needs** in the same vocabulary, plus its precedence,
expected duration, due, and the trust it requires.

**Dispatch is a match.** The candidates are the resources where
`card.needs ⊆ resource.has` and the capacity fits. ADR 0012's strategy ranks
them — cost, time, social capital — and the reason is recorded.

**Modes.** The same work may be done by more than one resource. Each is a mode
of the work, and the planner picks one. No tier is stored; the order by cost is
emergent and changes with the situation.

**An agent is a composite resource.** Its `has` includes a model, tools, git
write, and a workspace. The workspace is a capability (a container or a
machine), not a separate kind.

**The gate is a capability, not an agent.** A resource that `has` the check runs
it; no model is involved, and the gate never decides.

**Fallbacks, in order:**

1. dispatch an existing resource that has the needs;
2. otherwise **create** one — spin a container or a machine — if the setup cost
   is worth it;
3. otherwise **decompose** the card into parts joined by `waits on`, each with
   its own needs;
4. otherwise **block** the card: the `Block` change carries the rule, naming the
   missing capability.

**Dead workers are a reliability matter, not a custody fence.** A retry is a new
attempt on a new branch; that is the default. A fence is added only if evidence
shows two writers can collide on one branch.

## Consequences

- `Kind` does not become a tier ladder. Execution resources are records with
  capabilities, or a separate executor registry; where they live is open.
- A card's needs and a resource's capabilities are data. Adding a resource is a
  new record, not a branch in dispatch.
- The roster shows the chosen resource, the reason, the rejected resources, and
  the missing capability when a card blocks.
- The assignment ledger records the resource, the match, and the reason.
- Buying is per resource record — an isolate, a container, a warm machine, a
  Mac. The tier list is an output of their costs, not a thing we maintain.

## Alternatives considered

- **A fixed tier ladder.** Rejected: it conflates workload and substrate, and
  the cost order changes with the situation.
- **A resource is a machine.** Rejected: an agent is composite, and a workspace
  is a capability.
- **Dispatch by kind or tier.** Rejected: `needs`/`has` is finer and can express
  a Mac, a warm machine, or a container without a new kind.
- **A fence for every job.** Rejected until evidence; retries and per-attempt
  branches are simpler.

## Open

- The capability vocabulary, and who defines it: built in or per workspace.
- Where execution resources live: `Kind` rows or a separate executor registry.
- Capacity and reservation: how a resource is held for a run, and how the
  strategy treats availability (ADR 0012 open).
- The cost model: how per-second and per-month compare in one strategy.
- Decomposition: when a card is split, and how the parts' waits are ordered.
- Trust: which token and which data a resource may see (`policies/security.md`,
  `policies/data.md`).
- Whether the gate is a resource or a fixed step; this ADR says a capability.
