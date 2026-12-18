// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The questions command says what it does, and that it needs a running
//! model, before it builds or asks anything.

use std::process::Command;

#[test]
fn help_says_it_needs_a_running_model_and_runs_nothing() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["questions", "--help"])
        .output()
        .expect("the binary runs");
    let said = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0));
    assert!(
        said.starts_with(
            "usage: cargo xtask questions [--model PROVIDER/MODEL] [--mode none|look-up]..."
        ),
        "{said}"
    );
    assert!(
        said.contains("needs that model running and reachable, so it is part\nof no test run"),
        "{said}"
    );
    assert!(output.stderr.is_empty());
}
