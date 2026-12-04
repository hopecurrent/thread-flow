# 0022. The kept tape waits for stable views

- Status: Accepted
- Date: 2026-12-04
- Supersedes: 0015 in part (the kept tape leaves the gate)
- Affects: testkit (the tape), server (the kept sessions), screens (the page)
- Specs: `specs/04-server.md`, `specs/05-inference.md`

## Context

0015 makes a kept tape the gate's end-to-end proof: one recorded session replayed into a fresh
core, asserting every view, fault, and alarm turn by turn. As an oracle it is too wide. One tape
compares every view the core gives over the whole session, so each change to a view makes it fail
for a reason unrelated to the path it is meant to prove.

In one week four feature changes had to write the tape again (`63e6288`, `489f893`, `86436a2`, and
`fault-kind`). On 4 Dec a worker edited it by hand. A test whose expected value is repaired on every
merge stops being an oracle and becomes a second copy of the views.

## Decision

1. **The kept tape leaves the checks.** `crates/server/tests/tapes.rs`, the tapes under
   `crates/server/tests/tapes/`, and the helper only it used in `crates/server/tests/common/` are
   removed. The gate no longer replays a kept session.
2. **The end-to-end path is proved by the scenario baselines and the page tests until the views are
   stable.** The core's scenarios under `crates/service/tests/scenarios` play every view the core
   gives from the same recorded data, replay from their own tape to the same outcome, and the
   screens draw those baselines into their kept HTML. The path across mail, the core, the model,
   and the store is carried by the scenario files and the server's end-to-end test.
3. **The two ways to keep a tape stay.** `cargo xtask app --tape`, `cargo xtask live --tape`, and
   `cargo xtask keep-tape` still record a session and keep it. What changes is that the gate does
   not replay it. A kept tape is a recording a person can read and replay while the views move.

When a view's shape is stable enough that a change to it is rare, a new decision can put a kept
tape back in the gate. That decision supersedes this one; the recording tools are still here.

## Consequences

- A view change no longer rewrites a second oracle. The screens' kept HTML and the service's
  baselines are where a view change shows, and both are reviewed as a diff.
- The gate no longer holds that a whole recorded session replays turn by turn. The narrower claim
  it keeps is that each scenario replays to the same outcome and draws the same views.
- A session recorded from the app stays useful for triage. Nothing in it is compared on every run,
  so a tape that drifts is noticed when a person plays it, not at the gate.

## Alternatives considered

- **Keep the tape and re-record it on every view change.** Rejected: that is what four merges in a
  week did, and a hand edit on 4 Dec. An expected value written from the code under test is not an
  oracle.
- **Narrow the tape to the run's outcome only.** Rejected for now: the scenario baselines already
  hold the same claim over recorded data, and a second test of it is a second place to repair.
- **Remove `--tape` and `keep-tape` as well.** Rejected: recording a session is still the way a
  person reproduces what the app did, and the tools cost nothing when no test replays them.
