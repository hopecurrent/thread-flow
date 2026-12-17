// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The keep-dump command's plan: `cargo xtask keep-dump --plan` names the
//! dump it would keep and where, and does nothing.

use std::process::Command;

/// The binary's status and plan for `args`, with the home folder at `/home/p`.
fn plan(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("keep-dump")
        .arg("--plan")
        .args(args)
        .env("HOME", "/home/p")
        .output()
        .expect("the binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

/// `parts` joined under the made-up home `/home/p`, as this system joins a
/// path.
fn under_home(parts: &[&str]) -> String {
    parts
        .iter()
        .fold(std::path::PathBuf::from("/home/p"), |path, part| {
            path.join(part)
        })
        .display()
        .to_string()
}

#[test]
fn a_dump_by_number_is_in_the_live_data_folder() {
    let (ok, text) = plan(&["59", "raw-markdown"]);
    assert!(ok);
    assert!(
        text.contains(&under_home(&[
            "thread-flow-data",
            "dumps",
            "000059.view.json"
        ])),
        "{text}"
    );
}

#[test]
fn a_dump_by_number_of_a_named_instance_is_in_its_data_folder() {
    let (_, text) = plan(&["--name", "proto", "59", "raw-markdown"]);
    assert!(
        text.contains(&under_home(&[
            "thread-flow-data-proto",
            "dumps",
            "000059.view.json"
        ])),
        "{text}"
    );
}

#[test]
fn a_dump_by_path_is_that_file() {
    let (_, text) = plan(&["/tmp/000003.view.json", "raw-markdown"]);
    assert!(text.contains("keep /tmp/000003.view.json"), "{text}");
}

#[test]
fn the_fixture_goes_under_the_kept_views() {
    let (_, text) = plan(&["59", "raw-markdown"]);
    assert!(
        text.contains("app/screens/test/views/kept/raw-markdown.json"),
        "{text}"
    );
}

#[test]
fn a_fixture_name_with_a_slash_is_refused() {
    let (ok, _) = plan(&["59", "../elsewhere"]);
    assert!(!ok);
}

#[test]
fn a_fixture_name_in_capitals_is_refused() {
    let (ok, _) = plan(&["59", "Raw"]);
    assert!(!ok);
}

#[test]
fn a_missing_fixture_name_is_refused() {
    let (ok, _) = plan(&["59"]);
    assert!(!ok);
}

/// The binary's status and plan for `keep-tape` with `args`.
fn tape_plan(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("keep-tape")
        .arg("--plan")
        .args(args)
        .env("HOME", "/home/p")
        .output()
        .expect("the binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

#[test]
fn a_tape_by_number_of_a_named_instance_is_in_its_tapes() {
    let (_, text) = tape_plan(&["--name", "proto", "3", "first-run"]);
    assert!(
        text.contains(&under_home(&["thread-flow-data-proto", "tapes", "000003"])),
        "{text}"
    );
}

#[test]
fn a_tape_goes_under_the_programs_kept_tapes() {
    let (_, text) = tape_plan(&["3", "first-run"]);
    assert!(
        text.contains("crates/server/tests/tapes/first-run"),
        "{text}"
    );
}

#[test]
fn a_tape_fixture_name_with_a_slash_is_refused() {
    let (ok, _) = tape_plan(&["3", "../elsewhere"]);
    assert!(!ok);
}
