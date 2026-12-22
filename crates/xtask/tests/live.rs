// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The live command's plan: `cargo xtask live --plan` prints the hub's
//! command line for one instance and runs nothing.

use std::process::Command;

/// The binary's status and plan for `args`, with the home folder at `/home/p`.
fn plan(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("live")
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

/// The words of the plan's command line.
fn words(text: &str) -> Vec<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("   "))
        .unwrap_or_default()
        .split(' ')
        .map(String::from)
        .collect()
}

/// The word after `flag` in the plan's command line.
fn after(text: &str, flag: &str) -> Option<String> {
    let words = words(text);
    let at = words.iter().position(|word| word == flag)?;
    words.get(at + 1).cloned()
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
fn the_live_instance_keeps_its_data_in_the_plain_folder() {
    let (ok, text) = plan(&[]);
    assert!(ok);
    assert_eq!(
        after(&text, "--data").as_deref(),
        Some(under_home(&["thread-flow-data"]).as_str())
    );
}

#[test]
fn a_named_instance_keeps_its_data_in_its_own_folder() {
    let (_, text) = plan(&["--name", "demo"]);
    assert_eq!(
        after(&text, "--data").as_deref(),
        Some(under_home(&["thread-flow-data-demo"]).as_str())
    );
}

#[test]
fn the_port_defaults_to_1421() {
    let (_, text) = plan(&[]);
    assert_eq!(after(&text, "--port").as_deref(), Some("1421"));
}

#[test]
fn the_port_given_reaches_the_hub() {
    let (_, text) = plan(&["--port", "1430"]);
    assert_eq!(after(&text, "--port").as_deref(), Some("1430"));
}

#[test]
fn vites_port_is_refused() {
    let (ok, _) = plan(&["--port", "1420"]);
    assert!(!ok);
}

#[test]
fn a_port_that_is_not_a_number_is_refused() {
    let (ok, _) = plan(&["--port", "high"]);
    assert!(!ok);
}

#[test]
fn a_name_with_a_slash_is_refused() {
    let (ok, _) = plan(&["--name", "../elsewhere"]);
    assert!(!ok);
}

#[test]
fn an_unknown_option_is_refused() {
    let (ok, _) = plan(&["--nowhere"]);
    assert!(!ok);
}

#[test]
fn an_option_with_no_value_is_refused() {
    let (ok, _) = plan(&["--model"]);
    assert!(!ok);
}

#[test]
fn the_log_defaults_to_info() {
    let (_, text) = plan(&[]);
    assert_eq!(after(&text, "--log").as_deref(), Some("info"));
}

#[test]
fn no_model_is_passed_unless_one_is_asked_for() {
    let (_, text) = plan(&[]);
    assert_eq!(after(&text, "--model"), None);
}

#[test]
fn the_model_given_reaches_the_hub() {
    let (_, text) = plan(&["--model", "anthropic/claude-sonnet-4.6"]);
    assert_eq!(
        after(&text, "--model").as_deref(),
        Some("anthropic/claude-sonnet-4.6")
    );
}

#[test]
fn the_folder_given_reaches_the_hub() {
    let (_, text) = plan(&["--folder", "/work/here"]);
    assert_eq!(after(&text, "--folder").as_deref(), Some("/work/here"));
}

#[test]
fn network_logging_reaches_the_hub() {
    let (_, text) = plan(&["--network"]);
    assert!(words(&text).contains(&String::from("--network")));
}

#[test]
fn the_words_after_two_dashes_reach_the_hub_as_they_are() {
    let (_, text) = plan(&["--", "--character", "wren"]);
    assert_eq!(after(&text, "--character").as_deref(), Some("wren"));
}

#[test]
fn the_hub_refuses_to_dump() {
    let (ok, _) = plan(&["--dump"]);
    assert!(!ok);
}

#[test]
fn a_tape_asked_for_reaches_the_hub() {
    let (_, text) = plan(&["--tape"]);
    assert!(words(&text).contains(&String::from("--tape")));
}

#[test]
fn a_recording_folder_asked_for_reaches_the_hub() {
    let (_, text) = plan(&["--record-context", "/r/contexts"]);
    assert_eq!(
        after(&text, "--record-context").as_deref(),
        Some("/r/contexts")
    );
}
