# 0016. The bar is for shipped code

- Status: Accepted
- Date: 2026-11-27
- Affects: the workspace lint table, every test crate under `tests/`
- Specs: `specs/02-command-line-program.md`, `specs/03-the-core.md`, `specs/04-the-program.md`

## Context

`unwrap_used` is already `deny` and `.unwrap(` is zero across the tree — the code was migrated
`unwrap` → `expect` to meet it and then stopped. So the remaining debt sits one rung up:
`guardrails:expect_used:workspace` and `guardrails:panic:workspace`, about 1,200 expectations and
96 `panic!` calls, almost all in `tests/` crates where a failing assertion is how a test reports a
wrong answer.

Denying `expect` and `panic` at workspace scope without saying so conflates shipped code with test
code. A test's `panic!` is the oracle, not a defect.

## Decision

**The bar applies to shipped code.**

- `expect_used` and `panic` are denied at workspace scope, and the workspace is green with
  `cargo xtask check --all-targets`.
- Shipped `src` holds **zero** `.expect(` and zero `panic!`.
- Every test crate under `tests/` is exempt at its **crate root**, once, with a documented
  `#![allow(clippy::expect_used, clippy::panic)]`. The reason is the lint's own: a test fails
  loudly.
- The exemption is one policy applied at crate roots, never `#[allow]` scattered through test
  bodies.
- `unwrap_used` stays denied everywhere; it is already met.

## Consequences

- The lint table states the whole rule; a reader does not have to infer why tests are exempt.
- A shipped `src` that reaches for `expect` fails the build.
- A new test crate must add the one documented `#![allow]`, so the exemption is visible in review.
- The bar is honest: nothing is claimed off for test code silently.

## Alternatives considered

- **Convert the test sites to `Result` returns.** Rejected: churn across ~1,200 sites, and it makes
  a failing test quieter, not louder.
- **Narrow the profile scope to `--lib`/`--bins`.** Rejected: that is a change to the bar, and it
  hides the exemption; the crate-root allow is narrower and visible.

## Open

None.
