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
use thread_flow_server::{sandbox, stol};
use thread_flow_system::find_program;
use thread_flow_testkit::program::program;

/// The sandbox runtime `cargo xtask build packages` installs.
fn runtime() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../app/node_modules/@anthropic-ai/sandbox-runtime/dist/cli.js")
        .canonicalize()
        .expect("the sandbox runtime is installed: cargo xtask build packages")
}

fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    find_program("node", &path, &|candidate| candidate.is_file()).expect("Node is on the PATH")
}

/// The `PATH` of these folders, as this system writes one.
fn path_of(folders: &[&str]) -> std::ffi::OsString {
    std::env::join_paths(folders).expect("the folders make a PATH")
}

/// Runs `words` in a new folder of `scratch` with `limit`, and gives the
/// card, the question, and the outcome the runner reported.
fn run_in(scratch: &Scratch, words: &[&str], limit: Duration) -> (u64, u64, Outcome) {
    run_with(scratch, words, limit, None)
}

/// The same, by a runner whose scripts may run the `stol` binary kept at
/// `kept`.
fn run_with(
    scratch: &Scratch,
    words: &[&str],
    limit: Duration,
    kept: Option<PathBuf>,
) -> (u64, u64, Outcome) {
    let folder = scratch.join("card");
    fs::create_dir_all(&folder).expect("the folder");
    let (sent, got) = mpsc::channel();
    let sent = Mutex::new(sent);
    let node = node();
    // What the server lets a script read for the runtime (`src/run.rs`).
    let mut reads = vec![sandbox::package_of(&runtime()).expect("a folder")];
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
    )
    .with_stol(kept);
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
    let (card, id, outcome) = run_in(&scratch, &["sh", "-c", "printf hello"], runner::TIME_LIMIT);
    assert_eq!((card, id), (3, 7));
    assert_eq!(ran(outcome), (Some(0), String::from("hello")));
}

#[test]
fn a_failing_script_gives_its_status_and_standard_error() {
    let scratch = Scratch::new("runner-fails");
    let (_, _, outcome) = run_in(
        &scratch,
        &["sh", "-c", "echo out; echo wrong >&2; exit 3"],
        runner::TIME_LIMIT,
    );
    let (code, output) = ran(outcome);
    assert_eq!(code, Some(3));
    assert!(
        output.contains("out") && output.contains("wrong"),
        "{output}"
    );
}

/// `GATE-run`: a gate may need a file for a moment, as cargo's doc tests
/// do. Each script has a folder of its own for them, gone when it ends.
#[test]
fn gate_run_a_script_has_a_folder_for_its_temporary_files() {
    let scratch = Scratch::new("runner-temporary");
    let (_, _, outcome) = run_in(
        &scratch,
        &[
            "sh",
            "-c",
            "echo made > \"$TMPDIR/one\" && cat \"$TMPDIR/one\"",
        ],
        runner::TIME_LIMIT,
    );
    assert_eq!(ran(outcome), (Some(0), String::from("made\n")));
    let left = fs::read_dir(scratch.join("settings")).expect("the settings' folder");
    assert_eq!(left.count(), 0);
}

#[test]
fn a_script_writes_in_its_folder() {
    let scratch = Scratch::new("runner-writes");
    let (_, _, outcome) = run_in(
        &scratch,
        &["sh", "-c", "echo made > made.txt"],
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
    let (_, _, outcome) = run_in(&scratch, &["sh", "-c", &line], runner::TIME_LIMIT);
    assert_ne!(ran(outcome).0, Some(0));
    assert!(!outside.exists());
}

#[test]
fn a_script_reads_nothing_of_the_home_folder_it_was_not_given() {
    let scratch = Scratch::new("runner-home");
    let home = std::env::home_dir().expect("a home");
    let home = home.display().to_string();
    let (_, _, outcome) = run_in(&scratch, &["ls", "-A", &home], runner::TIME_LIMIT);
    let (code, output) = ran(outcome);
    // Where the folders a script is given are under the home, as a
    // checkout under the home is, the sandbox on Linux shows the folders on
    // the way to them, and no other name of the home; on macOS it refuses
    // the home whole.
    let on_the_way = given_under(Path::new(&home), &scratch);
    assert!(
        code != Some(0)
            || output
                .lines()
                .all(|name| on_the_way.iter().any(|way| way == name)),
        "{output}"
    );
}

/// The first names under `home` of the folders a script of [`run_in`] is
/// given: its own folders, in `scratch`, and Node's and the runtime's.
fn given_under(home: &Path, scratch: &Scratch) -> Vec<String> {
    let node = node();
    let given = [
        scratch.join("card"),
        sandbox::package_of(&runtime()).expect("a folder"),
        node.parent()
            .and_then(Path::parent)
            .map_or_else(PathBuf::new, Path::to_path_buf),
    ];
    given
        .iter()
        .filter_map(|folder| folder.strip_prefix(home).ok())
        .filter_map(|rest| rest.components().next())
        .map(|first| first.as_os_str().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_script_gets_only_the_kept_environment() {
    let scratch = Scratch::new("runner-env");
    let (_, _, outcome) = run_in(&scratch, &["env"], runner::TIME_LIMIT);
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

/// `PROG-script-git`: git stops when it may not read the person's
/// settings, which are in the home the sandbox closes.
#[test]
fn prog_script_git_a_script_makes_a_repository_and_commits_in_it() {
    let scratch = Scratch::new("runner-git");
    let line = "cd \"$TMPDIR\" && git init -q made && cd made && \
                git -c user.name=a -c user.email=a@example.invalid commit -q --allow-empty -m one && \
                git rev-list --count HEAD && git config --global --list";
    let (_, _, outcome) = run_in(&scratch, &["sh", "-c", line], runner::TIME_LIMIT);
    let (code, output) = ran(outcome);
    assert_eq!((code, output.trim()), (Some(0), "1"));
}

#[test]
fn a_script_past_its_time_limit_is_stopped() {
    let scratch = Scratch::new("runner-limit");
    let started = std::time::Instant::now();
    let (_, _, outcome) = run_in(&scratch, &["sleep", "30"], Duration::from_secs(1));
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
fn the_settings_close_the_home_and_open_only_the_folder_and_temporary_files_to_writing() {
    let walls = runner::settings(
        Some(Path::new("/Users/someone")),
        Path::new("/data/scratch/card-1"),
        Path::new("/data/temporary"),
        &[PathBuf::from("/Users/someone/.cargo")],
    );
    assert_eq!(
        walls["filesystem"]["denyRead"],
        serde_json::json!(["/Users/someone"])
    );
    assert_eq!(
        walls["filesystem"]["allowRead"],
        serde_json::json!([
            "/data/scratch/card-1",
            "/data/temporary",
            "/Users/someone/.cargo"
        ])
    );
    assert_eq!(
        walls["filesystem"]["allowWrite"],
        serde_json::json!(["/data/scratch/card-1", "/data/temporary"])
    );
    assert_eq!(walls["network"]["allowedDomains"], serde_json::json!([]));
}

/// A data folder, and where it keeps the `stol` binary of this tree's pin:
/// the folder is there and the binary is not.
fn kept_stol(test: &str) -> (Scratch, PathBuf) {
    let scratch = Scratch::new(test);
    let kept = stol::built(scratch.path()).expect("a pin").path;
    fs::create_dir_all(kept.parent().expect("a folder")).expect("the folder");
    (scratch, kept)
}

/// The same, with a stand-in file where the binary is kept.
fn stand_in_stol(test: &str) -> (Scratch, PathBuf) {
    let (scratch, kept) = kept_stol(test);
    fs::write(&kept, "a stand-in").expect("the stand-in");
    (scratch, kept)
}

/// `PROG-script-stol`: with the binary there, its folder ends the `PATH`.
#[test]
fn prog_script_stol_the_path_ends_with_the_binarys_folder_when_it_is_there() {
    let (_scratch, kept) = stand_in_stol("runner-stol-path");
    let path = runner::path_with(
        Some(&path_of(&["/own/bin", "/usr/bin"])),
        runner::stol_here(Some(&kept)),
    );
    let folder = kept.parent().expect("a folder").display().to_string();
    assert_eq!(path, Some(path_of(&["/own/bin", "/usr/bin", &folder])));
}

/// `PROG-script-stol`: with no binary there, the `PATH` is the server's own.
#[test]
fn prog_script_stol_the_path_is_unchanged_when_the_binary_is_not_there() {
    let (_scratch, kept) = kept_stol("runner-stol-no-path");
    let path = runner::path_with(
        Some(&path_of(&["/own/bin", "/usr/bin"])),
        runner::stol_here(Some(&kept)),
    );
    assert_eq!(path, Some(path_of(&["/own/bin", "/usr/bin"])));
}

/// `PROG-script-stol`: a server with no `PATH` gives the binary's folder.
#[test]
fn prog_script_stol_the_path_is_the_binarys_folder_when_the_server_has_none() {
    let path = runner::path_with(None, Some(Path::new("/data/stol/abc/stol")));
    assert_eq!(path, Some(std::ffi::OsString::from("/data/stol/abc")));
}

/// `PROG-script-stol`: the sandbox's settings name that one file to read,
/// and open nothing more to writing or to the network.
#[test]
fn prog_script_stol_the_settings_name_the_one_file_and_nothing_else_new() {
    let (_scratch, kept) = stand_in_stol("runner-stol-walls");
    let reads = [PathBuf::from("/opt/node")];
    let walls = runner::settings(
        Some(Path::new("/Users/someone")),
        Path::new("/data/place/1"),
        Path::new("/data/temporary"),
        &runner::reads_with(&reads, runner::stol_here(Some(&kept))),
    );
    assert_eq!(
        walls,
        serde_json::json!({
            "network": { "allowedDomains": [], "deniedDomains": [] },
            "filesystem": {
                "denyRead": ["/Users/someone"],
                "allowRead": ["/data/place/1", "/data/temporary", "/opt/node", kept.display().to_string()],
                "allowWrite": ["/data/place/1", "/data/temporary"],
                "denyWrite": [],
            },
        })
    );
}

/// `PROG-script-stol`: with no binary there, the settings are as before.
#[test]
fn prog_script_stol_the_settings_are_unchanged_when_the_binary_is_not_there() {
    let (_scratch, kept) = kept_stol("runner-stol-no-walls");
    let reads = [PathBuf::from("/opt/node")];
    assert_eq!(
        runner::reads_with(&reads, runner::stol_here(Some(&kept))),
        reads
    );
}

/// `PROG-script-stol`: a script that asks for `stol` where none is built
/// gets the shell's own answer, and one line on what to do.
#[test]
fn prog_script_stol_a_script_that_finds_no_stol_fails_as_the_shell_says_and_is_told_what_to_do() {
    let (scratch, kept) = kept_stol("runner-stol-missing");
    let (_, _, outcome) = run_with(
        &scratch,
        &["stol", "check", "tiny.stol.json"],
        runner::TIME_LIMIT,
        Some(kept),
    );
    let (code, output) = ran(outcome);
    assert_eq!(code, Some(127), "{output}");
    assert!(
        output.ends_with(
            "\n(stol is not on this device: run `cargo xtask stol`, then run the script again)"
        ),
        "{output}"
    );
}

/// `PROG-script-stol`: a script finds the binary by its bare name, after
/// the server's own `PATH`, and runs it inside the sandbox.
#[test]
fn prog_script_stol_a_script_runs_the_kept_binary_by_its_name() {
    let (scratch, kept) = kept_stol("runner-stol-runs");
    let kept = program(&kept, "echo the stand-in ran \"$@\"\n");
    let (_, _, outcome) = run_with(
        &scratch,
        &["stol", "check", "tiny.stol.json"],
        runner::TIME_LIMIT,
        Some(kept),
    );
    assert_eq!(
        ran(outcome),
        (
            Some(0),
            String::from("the stand-in ran check tiny.stol.json\n")
        )
    );
}

/// A weave of one way through, and one case that takes it, in the folder a
/// script runs in.
fn tiny_weave(scratch: &Scratch) {
    let folder = scratch.join("card");
    fs::create_dir_all(folder.join("cases")).expect("the folder");
    fs::write(
        folder.join("tiny.stol.json"),
        r#"{
  "weavecode": 0.1,
  "start": "posted",
  "state": {
    "posted": {
      "run": "validate",
      "move": [{ "completed": "accepted" }, { "failed": "rejected" }]
    },
    "accepted": {},
    "rejected": {}
  }
}
"#,
    )
    .expect("the weave");
    fs::write(
        folder.join("cases/01-a-valid-post-is-accepted.json"),
        r#"{
  "why": "A post that validates is accepted.",
  "weave": "../tiny.stol.json",
  "post": [{ "id": "p1" }],
  "answers": { "validate": { "p1": [{ "set": {} }] } },
  "expect": { "p1": { "trace": ["posted", "accepted"] } }
}
"#,
    )
    .expect("the case");
}

/// Runs `stol` with `words` on the tiny weave, inside the sandbox, with the
/// binary `cargo xtask stol` kept in the data folder `THREAD_FLOW_STOL_DATA`
/// names.
fn real_stol(test: &str, words: &[&str]) -> (Option<i32>, String) {
    let data = std::env::var("THREAD_FLOW_STOL_DATA").expect("THREAD_FLOW_STOL_DATA");
    let kept = stol::built(Path::new(&data)).expect("a pin").path;
    let scratch = Scratch::new(test);
    tiny_weave(&scratch);
    let (_, _, outcome) = run_with(&scratch, words, runner::TIME_LIMIT, Some(kept));
    ran(outcome)
}

/// `PROG-script-stol`: the real `stol check` runs inside the sandbox.
#[test]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn prog_script_stol_the_real_stol_checks_a_weave_inside_the_sandbox() {
    let (code, output) = real_stol("runner-stol-check", &["stol", "check", "tiny.stol.json"]);
    println!("{output}");
    assert_eq!((code, output.as_str()), (Some(0), ""));
}

/// `PROG-script-stol`: the real `stol test` runs a case inside the sandbox.
#[test]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn prog_script_stol_the_real_stol_runs_a_case_inside_the_sandbox() {
    let (code, output) = real_stol("runner-stol-test", &["stol", "test", "cases"]);
    println!("{output}");
    assert_eq!(code, Some(0), "{output}");
    assert!(output.contains("1 passed, 0 failed"), "{output}");
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// `PROG-script-stol`: a script that asked for a `stol` the shell did not
/// find is told what to do, in one line.
#[rstest::rstest]
#[case::not_found(&["stol", "check", "a.weave"], Some(127), false, true)]
#[case::in_a_shell_line(&["sh", "-c", "stol test a.weave"], Some(127), false, true)]
#[case::the_binary_is_there(&["stol", "check", "a.weave"], Some(127), true, false)]
#[case::another_program(&["cargo", "test"], Some(127), false, false)]
#[case::another_end(&["stol", "check", "a.weave"], Some(1), false, false)]
#[case::stopped(&["stol", "check", "a.weave"], None, false, false)]
fn prog_script_stol_a_missing_binary_is_named_only_when_the_shell_did_not_find_it(
    #[case] line: &[&str],
    #[case] code: Option<i32>,
    #[case] here: bool,
    #[case] noted: bool,
) {
    let note = runner::stol_note(&words(line), code, here);
    assert_eq!(
        note,
        noted.then(|| String::from(
            "stol is not on this device: run `cargo xtask stol`, then run the script again"
        ))
    );
}

#[test]
fn with_no_sandbox_no_script_runs() {
    let err = NoRunner
        .start(1, 1, Path::new("/tmp"), &[String::from("true")])
        .expect_err("refused");
    assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
}
