# 0015. End-to-end proof is a gated tape

- Status: Accepted, superseded in part by 0022 (the kept tape leaves the gate)
- Date: 2026-11-27
- Affects: program (the gate), testkit (the tape), channels (the fake mail), inference (the fake host), screens (the page)
- Specs: `specs/04-server.md`, `specs/05-inference.md`, `specs/07-channels.md`

## Context

Roadmap milestone 7, "End-to-end proof", has no decision of its own. Its "Done when" says the full
path works and the run is recorded, but "recorded" and "works" could mean three different proofs: a
gate test against fakes, a recorded demo from a real host, or a verified model of the run lifecycle.

They prove different things. A gate test proves the path and keeps proving it. A recorded demo
proves one real host answered once. A model proves the logic over interleavings but not the path.
A model cannot prove that IMAP, HTTP, and SQLite fit together; a gate test cannot prove every
interleaving of a lease.

## Decision

The 0.0.0 end-to-end proof is a **gated tape**.

- One email task runs through a cloned character on an OpenAI-compatible host: mail read, the core,
  the model call, the person's approval, the send, and the recorded run.
- The path runs against fakes and the maildir adapter, and the model call is a **tape**: a recorded
  exchange replayed, not re-generated.
- `cargo xtask check` replays the tape and asserts the recorded run. If the run changes without the
  tape changing, the gate fails.
- The tape is the oracle; the run is not re-derived from a live host in the gate.

## Consequences

- The proof is deterministic and runs on every save, like the rest of the gate.
- A change to the run's recorded shape is a deliberate tape change, visible in review.
- The proof covers the path, not the concurrency. The dispatcher's interleavings are the
  Stateright model's job (ADR 0012 and the dispatcher task), and this decision does not replace it.
- A real provider is never required to pass the gate.

## Alternatives considered

- **A recorded demo from a real host.** Rejected as the gate: it needs a key, a live host, and a
  stable recording, and it proves one run rather than the path.
- **A verified model of the whole path.** Rejected: a model cannot prove IMAP and SQLite fit
  together; it proves logic, not the wiring.
- **No recording, a unit test per step.** Rejected: it proves the steps, not that they compose.

## Open

- Whether a real-host recording becomes an optional overlay later, run outside the gate.
- How much of the tape is captured: the request and the turn, or the raw bytes.
- Whether the tape is shared by more than one milestone or grows per scenario.
