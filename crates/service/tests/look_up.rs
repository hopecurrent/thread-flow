// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A character looks something up in Thread Flow's own words
//! (`specs/10-knowledge.md`, `KB-start`; `specs/03-service.md`, `RUN-look-up`).

mod common;

use common::{Kit, kit_up};
use std::sync::{Arc, Mutex};
use thread_flow_protocol::DoerChoice;
use thread_flow_testkit::knowledge::FakeKnowledge;

/// A core handed the fake index, and the fake, which the test keeps.
fn handed() -> (Kit, FakeKnowledge) {
    let mut kit = kit_up();
    let fake = FakeKnowledge::new();
    kit.core.set_knowledge(Arc::new(Mutex::new(fake.clone())));
    (kit, fake)
}

/// The core holds the index the server hands it, and neither fills nor searches it on its own:
/// the server's start fills it (`KB-start`).
#[test]
fn the_core_holds_the_index_and_touches_it_on_no_start_of_its_own() {
    let (mut kit, fake) = handed();

    let _card = kit.new_card("do the work", DoerChoice::Character, &[]);

    assert_eq!((fake.indexes(), fake.searches()), (0, 0));
}
