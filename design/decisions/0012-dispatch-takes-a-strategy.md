# 0012. Dispatch takes a strategy

- Status: Accepted
- Date: 2026-11-27
- Affects: domain (the dispatcher), service, protocol (the roster view), screens
- Specs: `specs/01-domain.md`, `specs/03-service.md`, `specs/06-resources.md`

## Context

Roadmap milestone 6, "Dispatch and roster", has no decision of its own. Its "Done when" says a
task is assigned "by capability, availability, and cost", but its own open question asks whether
dispatch compares characters by price, quality, or only capability and availability. Those are
three different dispatchers.

They differ in what they need and what they can be wrong about. A capability-only dispatcher needs
nothing but the cast and the task. A cost-aware one needs a price catalog and a policy for ties. A
quality-aware one needs a measure of quality the product does not have. Picking one here would
pick one person's context for everyone.

The person's context differs: a solo developer optimises time, a small business optimises money,
and a shared workspace optimises who is free and who is owed a favour. The system should not decide
which of those matters; the person should.

## Decision

Dispatch chooses through a **strategy**, not a fixed formula. A strategy is a function from the
task, the cast, and the current load to a ranked choice, and it returns the **reason** for the
choice along with it.

- Built-in strategies ship: `capability-first` (capability and availability only), `cheapest`,
  `fastest`, and `balanced`.
- `balanced` weighs money, time, and social capital. It is the default, and its weights are the
  person's, set with them, not fixed by us.
- A strategy MUST return a reason a person can read. The roster view shows that reason, not just
  the choice.
- A strategy MUST be data or a small trait implemented by the dispatcher, never branches spread
  through the core.
- Social capital is a first-class input. Its measure is not decided here.
- The price catalog stays where ADR 0006 put it: a setting, not a strategy's own copy.

## Consequences

- The assignment ledger records the choice, the strategy, and the reason. A choice with no reason
  is a defect, not a log line.
- The roster view has something to explain; without a reason it could only show a name.
- A new strategy is an addition, not a change to the core.
- A strategy that cannot rank two characters MUST say so, rather than break the tie silently.
- Milestone 6 can be built before the measure of social capital exists: `capability-first` needs
  only the cast and the task.

## Alternatives considered

- **One fixed formula.** Rejected: it decides someone else's trade-off for them.
- **Capability and availability only.** Rejected as the only option: cost and time are real for a
  business, and the roadmap already names cost.
- **A quality score.** Rejected for now: there is no measure of quality the product can defend.
- **Let the screen rank.** Rejected: the rule belongs to the core; a screen that ranks is a second
  dispatcher.

## Open

- How social capital is measured, and whether it is a count, a balance, or a relationship graph.
- Whether the presets are editable, or only the weights of `balanced`.
- Whether the strategy is chosen per workspace, per person, or per task.
- Whether the dispatcher may spawn its own characters to do the work, as the owner raised. That is
  a larger change and does not block this decision.
