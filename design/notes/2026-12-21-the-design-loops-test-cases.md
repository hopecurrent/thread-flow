# The design loop's test cases

Date: 2026-12-21

This note records the seven `stol test` cases the design loop gained, and the
limit they found. It replaces the working record that stood at the repository's
root.

## The cases

The design loop (`weaves/design-loop/design-loop.stol.json`) had no cases; the
walk-through had six. The loop's seven use the same format, and `stol test`
runs them in this process, with no model, no key, no network, no command, and
no wait. Run them from the weave's folder:

    cd weaves/design-loop
    stol test cases

A case is one JSON file. It holds the records posted, how each command ends,
and each record's trace, `said` and `rests` (`stol/schema/case.schema.json`). A
state names the command it runs by its `take`, its `run` (a list joined with a
space, as `send work-item`), or its `query` (`ci`); `answers.<command>.<id>`
holds one answer for each call, in order.

| case | path it pins | rests |
|---|---|---|
| `statement-changes-code` | a plain statement with no title, angles read and issue drafted, every rung passed | `ready` finished |
| `issue-already-written` | a record with a title goes straight to `mechanical`, past the angles | `ready` finished |
| `statement-changes-no-code` | a question changes no code, so `read-issue` refuses it and the refusal goes back | `sent-back` returned |
| `command-cannot-run` | no model key at `read-angles`, tried again, then `broken` | `broken` failed |
| `ci-passes` | a sourced issue goes clean, waits on CI, `ci` passes, confirmed | `confirmed` finished |
| `ci-escapes` | CI fails a clean issue, so the escape goes out and the loop keeps it | `reported` finished |
| `ci-result-needs-a-named-post` | a CI result posted to the start misses `ci-result` | `sent-back` returned |

Each case pins a trace, the `said` names the weave's own moves imply, the
fields the record must hold, and how it rests, so a wrong weave fails. The
seven pass (`7 passed, 0 failed`), and a hand change to one state fails the
cases that end there.

## A case cannot reach `ci-result`

`stol check design-loop.stol.json` warns that the state `ci-result` is not the
start and no way out goes to it. The warning stands. A record reaches that
state only by `POST /records?state=ci-result` (the host places a record at the
state the request names; `crates/host/src/host.rs:632-637`). A `stol test`
case's `post` always sends `POST /records` with no state
(`crates/server/src/test/run.rs:327-340`, `query: None`), and a case has no
other way to name a state. No case reaches `ci-result` at all. Its
`run: ["remember", "ci-result"]` and its `unkept` way out never run under
`stol test`, and the warning stands.

This is a limit of `stol test` for an entry state that is not the start (the
case format has no `state` on a post), not a fault in the weave's moves. The
case `ci-result-needs-a-named-post` pins the reachable half. A CI result posted
to the weave's start misses `ci-result`; it has no title and no statement, so
it goes to `mechanical`, which refuses it there.
