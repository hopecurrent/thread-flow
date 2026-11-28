// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The runner of a card's local scripts (`src/runner.rs`), over the real
//! sandbox runtime: a script runs in its folder and gives back its status
//! and its output; it writes nowhere else, gets a clean environment, and is
//! stopped at its time limit.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

mod common;

use common::Scratch;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use thread_flow_ports::Runner;
use thread_flow_ports::host::Outcome;
use thread_flow_server::runner::{self, KEPT, NoRunner, OUTPUT_BYTES, ScriptRunner, tail};

/// The sandbox runtime `cargo xtask build packages` installs.
fn runtime() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../app/node_modules/@anthropic-ai/sandbox-runtime/dist/cli.js")
        .canonicalize()
        .expect("the sandbox runtime is installed: cargo xtask build packages")
}

fn node() -> PathBuf {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(':')
        .map(|folder| Path::new(folder).join("node"))
        .find(|candidate| candidate.is_file())
        .expect("Node is on the PATH")
}

/// Runs `words` in a new folder of `scratch` with `limit`, and gives the
/// card, the question, and the outcome the runner reported.
fn run_in(scratch: &Scratch, words: &[&str], limit: Duration) -> (u64, u64, Outcome) {
    let folder = scratch.join("card");
    fs::create_dir_all(&folder).expect("the folder");
    let (sent, got) = mpsc::channel();
    let sent = Mutex::new(sent);
    let node = node();
    let mut reads = vec![runtime().parent().expect("a folder").to_path_buf()];
    reads.extend(node.parent().and_then(Path::parent).map(Path::to_path_buf));
    let mut runner = ScriptRunner::new(
        node,
        runtime(),
        scratch.join("settings"),
        reads,
        limit,
        Arc::new(move |card, id, outcome| {
            let _ = sent.lock().expect("the lock").send((card, id, outcome));
        }),
    );
    let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    runner.start(3, 7, &folder, &words).expect("it starts");
    got.recv_timeout(Duration::from_secs(60))
        .expect("the script ends")
}

fn ran(outcome: Outcome) -> (Option<i32>, String) {
    match outcome {
        Outcome::Ran { code, output } => (code, output),
        other => panic!("a ran outcome, not {other:?}"),
    }
}

#[test]
fn a_script_gives_back_its_card_question_status_and_output() {
    let scratch = Scratch::new("runner-ok");
    let (card, id, outcome) = run_in(&scratch, &["/bin/echo", "-n", "hello"], runner::TIME_LIMIT);
    assert_eq!((card, id), (3, 7));
    assert_eq!(ran(outcome), (Some(0), String::from("hello")));
}

#[test]
fn a_failing_script_gives_its_status_and_standard_error() {
    let scratch = Scratch::new("runner-fails");
    let (_, _, outcome) = run_in(
        &scratch,
        &["/bin/sh", "-c", "echo out; echo wrong >&2; exit 3"],
        runner::TIME_LIMIT,
    );
    let (code, output) = ran(outcome);
    assert_eq!(code, Some(3));
    assert!(
        output.contains("out") && output.contains("wrong"),
        "{output}"
    );
}

#[test]
fn a_script_writes_in_its_folder() {
    let scratch = Scratch::new("runner-writes");
    let (_, _, outcome) = run_in(
        &scratch,
        &["/bin/sh", "-c", "echo made > made.txt"],
        runner::TIME_LIMIT,
    );
    assert_eq!(ran(outcome).0, Some(0));
    assert_eq!(
        fs::read_to_string(scratch.join("card/made.txt")).expect("made"),
        "made\n"
    );
}

#[test]
fn a_script_writes_nowhere_outside_its_folder() {
    let scratch = Scratch::new("runner-walls");
    let outside = scratch.join("outside.txt");
    let line = format!("echo escaped > {}", outside.display());
    let (_, _, outcome) = run_in(&scratch, &["/bin/sh", "-c", &line], runner::TIME_LIMIT);
    assert_ne!(ran(outcome).0, Some(0));
    assert!(!outside.exists());
}

#[test]
fn a_script_reads_nothing_of_the_home_folder_it_was_not_given() {
    let scratch = Scratch::new("runner-home");
    let home = std::env::var("HOME").expect("a home");
    let (_, _, outcome) = run_in(&scratch, &["/bin/ls", &home], runner::TIME_LIMIT);
    let (code, output) = ran(outcome);
    assert_ne!(code, Some(0), "{output}");
}

#[test]
fn a_script_gets_only_the_kept_environment() {
    let scratch = Scratch::new("runner-env");
    let (_, _, outcome) = run_in(&scratch, &["/usr/bin/env"], runner::TIME_LIMIT);
    let (code, output) = ran(outcome);
    assert_eq!(code, Some(0));
    assert!(KEPT.contains(&"PATH"));
    assert!(
        output.lines().any(|line| line.starts_with("PATH=")),
        "{output}"
    );
    // Cargo gives the test these; the script must not see them.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    assert!(!output.contains("CARGO_MANIFEST_DIR"), "{output}");
    assert!(!output.contains("CARGO_PKG_NAME"), "{output}");
}

#[test]
fn a_script_past_its_time_limit_is_stopped() {
    let scratch = Scratch::new("runner-limit");
    let started = std::time::Instant::now();
    let (_, _, outcome) = run_in(&scratch, &["/bin/sleep", "30"], Duration::from_secs(1));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    let (code, output) = ran(outcome);
    assert_eq!(code, None);
    assert!(output.contains("stopped after 1 seconds"), "{output}");
}

#[test]
fn a_script_that_does_not_exist_ends_with_a_failing_status() {
    let scratch = Scratch::new("runner-missing");
    let (_, _, outcome) = run_in(&scratch, &["/no/such/program"], runner::TIME_LIMIT);
    assert_ne!(ran(outcome).0, Some(0));
}

#[test]
fn the_tail_keeps_the_end_of_a_long_output() {
    assert_eq!(tail(b"short"), "short");
    let long = "x".repeat(OUTPUT_BYTES + 10) + "END";
    let kept = tail(long.as_bytes());
    assert!(kept.starts_with("(the start was left out)\n"));
    assert!(kept.ends_with("END"));
    assert!(kept.len() <= OUTPUT_BYTES + "(the start was left out)\n".len());
}

#[test]
fn the_settings_close_the_home_and_open_only_the_folder_to_writing() {
    let walls = runner::settings(
        Some(Path::new("/Users/someone")),
        Path::new("/data/scratch/card-1"),
        &[PathBuf::from("/Users/someone/.cargo")],
    );
    assert_eq!(
        walls["filesystem"]["denyRead"],
        serde_json::json!(["/Users/someone"])
    );
    assert_eq!(
        walls["filesystem"]["allowRead"],
        serde_json::json!(["/data/scratch/card-1", "/Users/someone/.cargo"])
    );
    assert_eq!(
        walls["filesystem"]["allowWrite"],
        serde_json::json!(["/data/scratch/card-1"])
    );
    assert_eq!(walls["network"]["allowedDomains"], serde_json::json!([]));
}

#[test]
fn with_no_sandbox_no_script_runs() {
    let err = NoRunner
        .start(1, 1, Path::new("/tmp"), &[String::from("true")])
        .expect_err("refused");
    assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
}
