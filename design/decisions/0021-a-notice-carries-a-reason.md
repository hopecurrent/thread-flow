# 0021. A notice carries a reason the person can hear

- Status: Accepted
- Date: 2026-12-01
- Affects: domain, service, ports, protocol, shell
- Specs: `specs/03-service.md`; `specs/08-voice.md`
- Supersedes in part: 0020

## Context

0020 says a notice carries no card body, no model text, and no key. Two of those three are
right and one is not, and 0020 does not distinguish them.

`no key` is a property of where a notice lands. A notice reaches a lock screen, a watch, and a
phone. No secret may ride it. That holds.

`no card body` and `no model text` were written against a wrapper that draws a screen: the shell
has the card, so a notice only has to say *that* something arrived and the view supplies the rest.
A wrapper with no screen has no view to fall back on. A notice that says only `(card, rule, at)`
tells a person in a corridor that C-17 wants them and cannot say why, for a day, until they sit
down. The failure the person must judge is the one thing the notice cannot carry.

The attention set is still a pure function and the rule is still the identity. What changes is
what a notice may *include*, not what makes two notices the same.

## Decision

A `Notice` may carry a `cause`: where it failed, what the host said, and optionally one
sentence a model wrote, marked as a hypothesis.

The service reads the run's reason when it raises the notice. A cause is not fetched by the
wrapper afterwards: a notice that says something arrived and cannot say why has not been
superseded in the respect that matters. The shape of the record is the seam's, in
`design/seams/voice.md`.

- The identity of a notice stays `(card, rule, at)`. A cause does not change dedupe.
- A cause is absent where there is nothing to say. `Notice.cause` is optional and silence is the
  default.
- A cause carries no key. The `no key` half of 0020 stands and is narrower than the other two.
- A model's words in a cause MUST be marked. A cause states facts only where a deterministic
  reader produced them; a model may add a hypothesis and no fact.
- The wrapper still decides how. A wrapper that draws a view MAY ignore the cause.

## Consequences

- The `Notify` port's record gains one optional field.
- `ATTN-*` and `NOTIFY-*` in `specs/03-service.md` are amended where they say a notice carries no
  body.
- 0020's Consequences say a notice is one fixed event to the hub's own log. That stands; what
  changes is the event's content, not its kind or its count.
- The run records a reason that is worth carrying, which is work in its own right: today the
  reason defaults to `no reason given`.
- A phone wrapper becomes able to say why without a view. That is the whole point.
- 0020 stands for everything except the two clauses named here.
