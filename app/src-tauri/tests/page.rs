// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Baseline of the shell's own page, the one it shows when the core cannot
//! start: its whole HTML, one tag on each line. A change in what the page
//! says is a diff a person reviews.

use thread_flow_shell_lib::waiting::{page, words};

#[test]
fn the_page_for_a_core_that_could_not_start_reads_as_kept() {
    let html = page(
        "the store: database disk image is malformed <and more>",
        &words().expect("the words"),
    );
    insta::assert_snapshot!("page-down", html.replace("><", ">\n<"));
}
