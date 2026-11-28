// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The release's plan: `cargo xtask release --plan` names the version, the
//! next one, and each commit's subject, and changes nothing.

use std::process::Command;

/// The release's plan for this tree.
fn plan() -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["release", "--plan"])
        .output()
        .expect("the binary runs");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The subjects of the commits the plan names.
fn subjects(plan: &str) -> Vec<String> {
    plan.split("\"chore(release): ")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn each_commit_a_release_makes_starts_with_a_word_the_hook_takes() {
    let said = subjects(&plan());
    let changelog = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../CHANGELOG.md");
    let expected = if changelog.exists() { 2 } else { 1 };
    assert!(
        said.len() == expected
            && said
                .iter()
                .all(|subject| subject.starts_with(|c: char| c.is_ascii_lowercase())),
        "{said:?}"
    );
}

#[test]
fn the_plan_names_the_version_this_tree_builds() {
    assert!(
        plan().starts_with(&format!("== release {}, then ", env!("CARGO_PKG_VERSION"))),
        "{}",
        plan()
    );
}
