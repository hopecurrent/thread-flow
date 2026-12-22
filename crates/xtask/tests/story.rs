// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The story command reads a kept tape and names the spine's steps:
//! `cargo xtask story TAPE [--json]`. The tape is one the repo keeps
//! (`crates/server/tests/tapes/`), a real recording of a session.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The repo's root.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the repo's root")
}

/// The kept tape the story is read from.
fn tape() -> PathBuf {
    root().join("crates/server/tests/tapes/first-session")
}

/// Runs `cargo xtask story` with `args`, and gives its status and output.
fn run(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("story")
        .args(args)
        .output()
        .expect("the binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

/// The story's steps, read from the JSON the command prints.
fn steps(json: &str) -> Vec<serde_json::Value> {
    let value: serde_json::Value = serde_json::from_str(json).expect("the story is JSON");
    value["steps"]
        .as_array()
        .cloned()
        .expect("the story's steps")
}

#[test]
fn the_story_of_a_kept_tape_reads_as_json() {
    let (ok, text) = run(&[tape().to_str().expect("the tape's path"), "--json"]);
    assert!(ok, "the story is read: {text}");
    let steps = steps(&text);
    let names: Vec<&str> = steps
        .iter()
        .map(|step| step["step"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        names,
        [
            "said",
            "drafted",
            "ready",
            "weave-started",
            "record-finished",
            "branch",
            "landed",
            "accepted",
        ]
    );
    let read: Vec<bool> = steps
        .iter()
        .map(|step| step["read"].as_bool().unwrap_or(false))
        .collect();
    // The kept tape is a person's card: it holds readiness, the landing and
    // the acceptance, and is silent on the rest.
    assert_eq!(read, [false, false, true, false, false, false, true, true]);
    assert_eq!(steps[2]["text"], "the card made ready: promised");
    assert_eq!(steps[6]["text"], "the change landed: source.land");
    assert_eq!(steps[7]["text"], "the person accepted");
}

#[test]
fn the_story_prints_one_line_for_each_step() {
    let (ok, text) = run(&[tape().to_str().expect("the tape's path")]);
    assert!(ok, "the story is read: {text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 8);
    assert_eq!(lines[0], "said: the tape holds no say");
    assert_eq!(lines[2], "ready: the card made ready: promised");
    assert_eq!(lines[6], "landed: the change landed: source.land");
    assert_eq!(lines[7], "accepted: the person accepted");
}
