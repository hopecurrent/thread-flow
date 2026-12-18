// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The knowledge command refuses a command line with no question, before it
//! builds anything.

use std::process::Command;

#[test]
fn no_question_is_refused_with_the_usage() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("knowledge")
        .output()
        .expect("the binary runs");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "xtask knowledge: a question is needed\nusage: cargo xtask knowledge QUESTION... [--most N] [--data DIR]\n"
    );
    assert!(output.stdout.is_empty());
}
