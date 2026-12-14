// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The weave port's contract suite over the fake (`specs/11-weaves.md`,
//! `WEAVE-contract`, with `WEAVE-calls`, `WEAVE-bounds`, `WEAVE-timeout`,
//! `WEAVE-error`, and `WEAVE-key`). The checks are in
//! `thread_flow_testkit::weave_contract`; each test's name holds its id.

use thread_flow_testkit::weave::FakeWeave;
use thread_flow_testkit::weave_contract::WRITTEN;

thread_flow_testkit::weave_contract!(FakeWeave::following(WRITTEN));
