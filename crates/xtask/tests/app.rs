// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The app command's plan: `cargo xtask app --plan` prints the environment
//! the shell hands the core it links, and the shell, and runs nothing.

use std::process::Command;

/// The binary's status and plan for `args`, with the home folder at `/home/p`.
fn plan(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("app")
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

/// The value the plan gives `name`, from its `NAME=value` words.
fn value(text: &str, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    text.lines()
        .find_map(|line| line.strip_prefix("   "))
        .unwrap_or_default()
        .split(' ')
        .find_map(|word| word.strip_prefix(prefix.as_str()))
        .map(String::from)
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
fn the_app_keeps_its_data_in_the_plain_folder() {
    let (ok, text) = plan(&[]);
    assert!(ok);
    assert_eq!(
        value(&text, "THREAD_FLOW_DATA").as_deref(),
        Some(under_home(&["thread-flow-data"]).as_str())
    );
}

#[test]
fn a_named_app_keeps_its_data_in_its_own_folder() {
    let (_, text) = plan(&["--name", "proto"]);
    assert_eq!(
        value(&text, "THREAD_FLOW_DATA").as_deref(),
        Some(under_home(&["thread-flow-data-proto"]).as_str())
    );
}

#[test]
fn the_model_given_reaches_the_core_through_the_environment() {
    let (_, text) = plan(&["--model", "anthropic/claude-sonnet-4-6"]);
    assert_eq!(
        value(&text, "THREAD_FLOW_MODEL").as_deref(),
        Some("anthropic/claude-sonnet-4-6")
    );
}

#[test]
fn no_model_is_set_unless_one_is_asked_for() {
    let (_, text) = plan(&[]);
    assert_eq!(value(&text, "THREAD_FLOW_MODEL"), None);
}

#[test]
fn network_logging_reaches_the_core_through_the_environment() {
    let (_, text) = plan(&["--network"]);
    assert_eq!(value(&text, "THREAD_FLOW_NETWORK").as_deref(), Some("1"));
}

#[test]
fn the_folder_given_reaches_the_core_through_the_environment() {
    let (_, text) = plan(&["--folder", "/work/here"]);
    assert_eq!(
        value(&text, "THREAD_FLOW_FOLDER").as_deref(),
        Some("/work/here")
    );
}

#[test]
fn the_log_defaults_to_info() {
    let (_, text) = plan(&[]);
    assert_eq!(value(&text, "THREAD_FLOW_LOG").as_deref(), Some("info"));
}

#[test]
fn a_port_is_refused() {
    let (ok, _) = plan(&["--port", "1430"]);
    assert!(!ok);
}

#[test]
fn words_for_the_core_are_refused() {
    let (ok, _) = plan(&["--", "--character", "wren"]);
    assert!(!ok);
}

#[test]
fn dumping_reaches_the_shell_through_the_environment() {
    let (_, text) = plan(&["--dump"]);
    assert_eq!(value(&text, "THREAD_FLOW_DUMP").as_deref(), Some("1"));
}

#[test]
fn no_dumping_unless_it_is_asked_for() {
    let (_, text) = plan(&[]);
    assert_eq!(value(&text, "THREAD_FLOW_DUMP"), None);
}

#[test]
fn a_tape_reaches_the_shell_through_the_environment() {
    let (_, text) = plan(&["--tape"]);
    assert_eq!(value(&text, "THREAD_FLOW_TAPE").as_deref(), Some("1"));
}

#[test]
fn a_recording_folder_reaches_the_shell_through_the_environment() {
    let (_, text) = plan(&["--record-context", "/r/contexts"]);
    assert_eq!(
        value(&text, "THREAD_FLOW_RECORD_CONTEXT").as_deref(),
        Some("/r/contexts")
    );
}
