# Report, Nov 30, 2026: the issue gate and the ready pool

**Status.** Proposal. This records the owner’s workflow for an issue that may become work. It
changes no rule yet.

**Reader.** Anyone who opens an issue, writes an issue bot, or runs the queue.

## What the owner asked

The owner asked for a gate where:

- the template is just there;
- a deterministic check reads the issue and returns a pass or a comment;
- a passing issue goes to an issue bot, which returns a pass, a comment, or closes it;
- a passing issue goes to the owner, who accepts, comments, or closes it;
- an accepted issue goes through one more deterministic check and becomes ready;
- ready issues enter the ready pool;
- the queue invites sessions from the pool;
- an issue edited after ready loses its place in the pool and its invitations, but work already
  started may finish;
- ready means “could be worked on,” never “worth doing.”

The owner also asked that a model may take part in a gate, provided a deterministic check is part
of it.

## The flow

```text
issue opened
  -> template
  -> deterministic check: pass | comment
  -> issue bot: pass | comment | close
  -> owner: accept | comment | close
  -> deterministic check: pass
  -> ready
  -> ready pool
  -> queue: invite
  -> session: take
```

The template is static. It gives the fields; it is not the gate.

## The steps

**The deterministic check.** It reads the issue body and returns a pass or a comment. It checks
the required fields: target, base, goal, definition of done, verification, non-goals, surface,
dependencies, and the proof plan for a change that holds money, legal standing, or custody. It
does not decide value.

**The issue bot.** It reads the issue and returns a pass, a comment, or a close. It is the
spinner. It can ask numbered questions, find duplicate or similar work, propose a split, and draft
a thread. It does not mark ready and does not take the work.

**The owner.** The owner accepts, comments, or closes. Accept is not the same as “worth doing”; it
is the authority to put the issue in the pool.

**The final deterministic check.** It confirms the accepted issue still passes the structural
check. Only then is the issue ready.

**The ready pool.** Ready issues live there. The ready pool is not the same as “worth doing.” It is the
set of issues that could be invited.

**The queue.** The queue reads the ready pool and invites a session. It does not take the work; a session takes it.

## Similar work

The issue bot looks for similar or duplicate work after the owner accepts, or before the issue
enters the pool. The result goes to the issue bot’s comment. The owner decides whether the issue is
a duplicate, a competitor, or additive.

## Cost and benefit

Benefit and cost are estimated on the step from ready to the ready pool, or before an invitation. The
estimate is not a gate on readiness. A ready issue may still be too expensive or too low in value
to start.

## Editing after ready

When an issue changes after it is ready:

- its invitations are withdrawn;
- it leaves the ready pool;
- work already started is not stopped automatically;
- it may still finish and may still be accepted;
- the issue says whether the change needs a revert or is benign.

Severity decides whether the running work stops. Ready does not mean the work is current; it means
it was current when the invitation was made.

## The issue bot and the gate

A model may take part in the gate. It does not replace the deterministic check. The deterministic
check must be part of the same gate, and its result must be recorded with the model’s comment.

## What this asks of the spec

The spec needs a workflow section for the issue gate, the ready pool, the edit rule, and the bot’s
limits. It does not need a new project name or a new tool.

## What is not decided

- whether the ready pool is a label, a table, or a separate service
- who estimates cost and benefit
- which severity stops running work
- where the gate’s audit record lives
- whether the issue bot may close an issue, or only recommend closing
