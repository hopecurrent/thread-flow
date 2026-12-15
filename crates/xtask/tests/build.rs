// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The build command's plan: `cargo xtask build --plan` names each part in
//! order and runs nothing.

use std::process::Command;

/// The binary's plan for `args`.
fn plan(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("build")
        .args(args)
        .output()
        .expect("the binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

/// The `== build PART` lines' parts, in order.
fn order(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("== build "))
        .collect()
}

#[test]
fn the_plan_names_every_part_in_order() {
    let (ok, text) = plan(&["--plan"]);
    assert!(ok);
    assert_eq!(
        order(&text),
        [
            "packages",
            "domain",
            "cli",
            "server",
            "rubric",
            "protocol",
            "inference",
            "walk",
            "channels",
            "ports",
            "persistence",
            "service",
            "testkit",
            "screens",
            "shell",
        ]
    );
}

#[test]
fn the_plan_keeps_the_declared_order_not_the_asked_one() {
    let (ok, text) = plan(&["--plan", "service", "packages"]);
    assert!(ok);
    assert_eq!(order(&text), ["packages", "service"]);
}

#[test]
fn an_unknown_part_is_refused() {
    let (ok, _) = plan(&["--plan", "nowhere"]);
    assert!(!ok);
}

#[test]
fn the_shell_builds_with_the_bundles_settings() {
    let (ok, text) = plan(&["--plan", "shell"]);
    assert!(ok);
    assert!(text.contains("tauri.bundle.conf.json"), "{text}");
}
