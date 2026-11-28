// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Baselines of the command-line program's words: each session in
//! `tests/transcripts/` is a list of command lines, read and run as the
//! program reads and runs them, in order, over one store, with the clock a
//! minute later for each line. What each one prints, and how it ends, is kept
//! as a transcript, so any change in what a person or a script reads from the
//! program is a diff a person reviews (`cargo insta review`).

use rstest::rstest;
use serde::Deserialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use thread_flow_cli::command::{Asked, HELP, VERSION, read};
use thread_flow_cli::run::run;
use thread_flow_persistence::MemoryStore;

/// One session: what it shows, and its command lines, each with the
/// caller's variable when it sets one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Session {
    #[allow(dead_code, reason = "read by a person, not by the test")]
    about: String,
    lines: Vec<Line>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    args: Vec<String>,
    #[serde(default)]
    r#as: Option<String>,
    #[serde(default)]
    stdin: String,
}

/// The first line's time: 2026-11-21T12:00:00Z.
fn first() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_262_400)
}

/// An argument as a shell would need it written.
fn quoted(arg: &str) -> String {
    if arg.is_empty() || arg.chars().any(|c| c.is_whitespace() || c == '\'') {
        format!("'{}'", arg.replace('\'', "'\\''"))
    } else {
        arg.to_owned()
    }
}

/// What one line prints and how it ends, as the program would.
fn transcript(session: &Session) -> String {
    let mut store = MemoryStore::new();
    let mut said = String::new();
    for (at, line) in session.lines.iter().enumerate() {
        let args: Vec<OsString> = line.args.iter().map(OsString::from).collect();
        let caller = line
            .r#as
            .as_deref()
            .map(|who| format!(" (as {who})"))
            .unwrap_or_default();
        let shown: Vec<String> = line.args.iter().map(|arg| quoted(arg)).collect();
        said.push_str(&format!("$ thread-flow-cli {}{caller}\n", shown.join(" ")));
        let asked = read(
            &args,
            Some("store"),
            line.r#as.as_deref(),
            &mut line.stdin.as_bytes(),
        );
        let now = first() + Duration::from_secs(60 * at as u64);
        let ended = match asked {
            Err(message) => format!("error: {message}\n[exit 2]"),
            Ok(Asked::Help) => format!("{HELP}\n[exit 0]"),
            Ok(Asked::Version) => format!("{VERSION}\n[exit 0]"),
            Ok(Asked::Run {
                caller, command, ..
            }) => match run(&command, &caller, now, &mut store) {
                Ok(printed) => {
                    let note = printed
                        .note
                        .map(|note| format!("\nnote: {note}"))
                        .unwrap_or_default();
                    format!("{}{note}\n[exit 0]", printed.output)
                }
                Err(failed) => format!("error: {}\n[exit {}]", failed.message(), failed.status()),
            },
        };
        said.push_str(&format!("{}\n\n", ended.trim_start_matches('\n')));
    }
    said
}

#[rstest]
fn each_session_prints_as_kept(#[files("tests/transcripts/*.json")] file: PathBuf) {
    let name = file
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("a name");
    let session: Session =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("the session"))
            .expect("the session reads");
    insta::with_settings!({ snapshot_path => Path::new("transcripts").join("baselines"), prepend_module_to_snapshot => false }, {
        insta::assert_snapshot!(name, transcript(&session).replace(env!("CARGO_PKG_VERSION"), "<version>"));
    });
}
