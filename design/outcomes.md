# Outcomes first

Status: design note, 2026-11-27. Explains why Thread Flow states outcomes instead of steps, and
why durable states are what make a policy-based dispatcher possible. It requires nothing; the
specs require.

## The claim

A person should state the outcome, not the procedure. "Get the checkout test fixed and merged."
"Why did SMB retention drop in Q3." "Handle this thread until Monday." The person supplies the
*what* and the *why*. The dispatcher supplies the *how*. Policy supplies the *may*.

That is the whole product in one sentence. Everything below is why states are the mechanism that
makes it work.

## Why a workflow graph is the wrong shape

A workflow graph asks the person to design the steps in advance. That works when the path is
known. It fails when the path is not: "find out why the build broke" has no fixed steps. The
person does not know whether the answer is in the logs, the git history, or the issue tracker.
Guessing the path in advance is the work the person wanted to delegate.

A dispatcher asks for the end state and lets the path be chosen at run time. The unit of work is
not a step. It is a commitment: a requester, a doer, and a state the work passes through until the
outcome is reached.

## The state is the outcome

The task ledger already models this. A task is a commitment with named states: draft, requested,
promised, reported done, accepted, and the ways off the path. The state is not bookkeeping. It is
the answer to "where is this outcome right now."

This matters because the person does not supervise the work. They supervise the states. Every
state is a place where the system can stop, report, wait for a person, or hand off. A step-by-step
script cannot do that, because the script is the authority. A state machine can, because the
ledger is the authority and the person can act on any state.

## The state that matters most: waiting on the world

The most important state in real work is the one workflows do not have: **sent, and now waiting on
the world.** The work is not running. The work is not done. The system has done its part, and the
outcome now depends on something outside its control: a reply, a vendor, a review, a payment, a
decision by someone else.

`specs/07-channels.md` makes this a first-class state. A card that sent a message stands as
waiting on external while it holds a send no reply answers. A run that ends after a send does not
report the card done. A reply that names the sent message resumes the card. The state is durable,
inspectable, and resumable.

Why this is valuable for a policy-based dispatcher:

- **It separates "we did our part" from "it is done."** Without this state, a send looks like
  completion. The system reports success and the person learns the truth a week later. With it,
  the system tells the truth: we are waiting, and here is what we are waiting for.
- **It is where policy earns its keep.** A waiting card is the cheapest possible interrupt: the
  person does not need to be involved, and the system does not need to poll the person. Policy
  decides what to do when the wait ends: accept, escalate, retry, or ask. The decision is made
  once, not on every check.
- **It is the honest unit of accountability.** "Waiting on external since Tuesday, no reply" is a
  sentence a manager can act on. "Running" is not.
- **It scales without a human.** A hundred waiting cards cost almost nothing. A hundred running
  cards cost models and attention. The state tells the dispatcher which is which.

The person's intuition is right: waiting is one of the most important states for work to be in. It
is also the state most agent products collapse into "done" or "failed," which is why they need a
person to watch them.

## Denied by rule 7, never "model decided"

The second thing states buy is explainability. A policy decision is a state with a reason. "Denied
by rule 7" is auditable: the person can read rule 7, change it, and know the next decision
changes. "The model decided" is not auditable: there is no rule to read and no change to make.

This is the design principle for policy: **every decision names the rule that made it.** The model
proposes. The policy decides. The ledger records which rule fired. The three-valued permission
already in the core — *alone*, *propose*, *never* — is the smallest version of this. A kind with
no row is *never*, and the reason is the absence of a rule, which is itself a rule.

The value is not just correctness. It is speed. A decision that names its rule can be trusted
without a person. A decision that names a model cannot. Policy acting in place of negotiation is
the efficiency: the negotiation happened once, when the rule was written, and every later decision
is free.

## Examples

Each example states an outcome. The state column is what the dispatcher reports while it works.

| outcome the person states | why a workflow fails here | states the dispatcher reports |
|---|---|---|
| "Get the flaky checkout test fixed and merged." | The path depends on the failure: flake, regression, or environment. | requested → promised → running → reported done → accepted; or waiting on review |
| "Find out why the nightly build started failing Tuesday." | The answer could be in logs, git, or the tracker. The path is unknown. | requested → running → waiting on external (a person who knows) → reported done |
| "Why did Q3 retention drop in SMB, and what should we do?" | The analysis path is exploratory, not a fixed pipeline. | requested → running → reported done → accepted, with an artifact |
| "Turn this customer call into the top five issues and file them." | Deduplication needs judgment against the backlog. | requested → running → waiting on approval for ambiguous ones → reported done |
| "Handle this thread until Monday." | Routine replies are fine; commitments of money are not. | requested → running → waiting on external after each send → accepted |
| "Get me three quotes for this." | The work is mostly waiting on vendors. | requested → running → waiting on external → running → reported done |
| "Keep the launch channel from going sideways this week." | A standing condition, not a discrete task. | requested → running, with a daily check-in as a state |

The pattern: the person states the outcome, the dispatcher holds the state, policy decides what
needs the person, and the ledger records why. The waiting states are not an edge case. They are
where most real work lives.

## What this implies for the design

- **The ledger is the authority.** Outcomes are states in the ledger, not steps in a script. The
  dispatcher reads the ledger to decide what is ready, what is waiting, and what needs a person.
- **Assignments carry states.** An assignment is a durable link between a task and a resource,
  with its own state, lease, and reason. Waiting-on-external is an assignment state, not a task
  state, because it belongs to the send, not the promise.
- **Policy is a first-class object.** Every decision names its rule. The rule is readable, and the
  decision is auditable. The model proposes; the policy decides.
- **The attention layer is the product.** What needs the person now is computed from states:
  questions, approvals, failures, and finished work to check. A waiting card is not attention. A
  denied card is.
- **Interrupts are the unit of value.** The metric is not tasks completed. It is interruptions
  prevented per week, per rule. A policy that never prevents an interrupt is overhead.

## Open questions

- Which states are task states and which are assignment states. Waiting on a person and waiting on
  the world may be different things.
- How a standing condition ("keep this true") is modeled without becoming a task that never ends.
- How long a waiting card waits before it lapses or escalates, and who decides.
- Whether policy rules are written by the person, shipped as defaults, or both.
