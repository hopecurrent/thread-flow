// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The migrate command finds the data folders that hold a store, and leaves
//! the rest alone.

use std::fs;
use std::process::Command;

/// The plan for a home folder holding `folders`, each with a store when its
/// flag says so.
fn plan_over(test: &str, folders: &[(&str, bool)]) -> String {
    let home = std::env::temp_dir().join(format!("xtask-migrate-{test}-{}", std::process::id()));
    // A folder left from an earlier run goes first; none is no failure.
    drop(fs::remove_dir_all(&home));
    fs::create_dir_all(&home).expect("the home folder");
    for (folder, store) in folders {
        fs::create_dir_all(home.join(folder)).expect("a folder");
        if *store {
            fs::write(home.join(folder).join("thread-flow.sqlite"), b"").expect("a store");
        }
    }
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["migrate", "--plan"])
        .env("HOME", &home)
        .output()
        .expect("the binary runs");
    fs::remove_dir_all(&home).expect("the home folder goes");
    String::from_utf8_lossy(&output.stdout).replace(&home.display().to_string(), "~")
}

/// The folder `name` in the home the plan names `~`, as this system joins a
/// path.
fn in_home(name: &str) -> String {
    std::path::Path::new("~").join(name).display().to_string()
}

#[test]
fn every_data_folder_with_a_store_is_migrated_the_live_one_first() {
    let plan = plan_over(
        "found",
        &[
            ("thread-flow-data-proto", true),
            ("thread-flow-data", true),
            ("thread-flow-data-empty", false),
            ("elsewhere", true),
        ],
    );
    assert_eq!(
        plan,
        format!(
            "== migrate 2 data folder(s)\n   thread-flow-hub --data {} --migrate\n   thread-flow-hub --data {} --migrate\n",
            in_home("thread-flow-data"),
            in_home("thread-flow-data-proto")
        )
    );
}

#[test]
fn a_home_with_no_store_migrates_nothing() {
    assert_eq!(plan_over("none", &[]), "== migrate 0 data folder(s)\n");
}
