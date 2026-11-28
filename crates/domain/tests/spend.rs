// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What the models cost, summed from the use entries (`src/spend.rs`).
use std::time::{Duration, UNIX_EPOCH};
use thread_flow_domain::spend;

#[test]
fn a_clock_in_the_first_days_of_1970_does_not_run_below_the_epoch() {
    // The week that holds the epoch's first days starts before the epoch, and
    // a day count cannot go below zero: the sum must still come out.
    for day in 0..8 {
        let now = UNIX_EPOCH + Duration::from_secs(day * 86_400);
        let spent = spend::of(&[], now);
        assert!(spent.keys.is_empty());
    }
}
