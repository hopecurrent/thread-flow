// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The recording of the model boundary (`src/recording.rs`): one file for
//! each run, holding each model request and its answer, whole, and never a
//! line in the log (`RECORD-flag`, `RECORD-whole`, `RECORD-not-log`).

mod common;

use common::{Captured, Scratch, capture};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use thread_flow_inference::{Recorded, Recording, Request, Wire};
use thread_flow_server::log::{Level, Trace};
use thread_flow_server::recording::{RECORD_SUFFIX, Recorder};

/// One model request, with a header that must never be kept.
fn request() -> Request {
    Request {
        url: String::from("http://127.0.0.1:11434/v1/chat/completions"),
        headers: vec![(String::from("authorization"), String::from("Bearer SECRET"))],
        body: serde_json::json!({
            "model": "llama3",
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{"type": "function", "function": {"name": "read"}}],
        })
        .to_string(),
    }
}

/// The reply a host answers with.
fn reply_body() -> &'static str {
    r#"{"choices":[{"message":{"role":"assistant","content":"hello"}}]}"#
}

/// Begins a recording in `folder` under a log the test holds, so the
/// `context.started` line is written where the test can read it. Every test
/// here begins a recording through this, so the event's callsite is always
/// hit with a subscriber that wants it.
fn begin(folder: &Path) -> (Arc<Recorder>, Captured) {
    let kept = capture(Level::Info, Trace::Events);
    let recorder = Arc::new(Recorder::begin(folder).expect("the recording begins"));
    (recorder, kept)
}

/// The lines of the recording in `file`, each read as JSON.
fn lines(file: &Path) -> Vec<Value> {
    std::fs::read_to_string(file)
        .expect("the recording is there")
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is one JSON object"))
        .collect()
}

/// The one file this run's recording is in.
fn file(folder: &Path) -> std::path::PathBuf {
    folder.join(format!("000001.{RECORD_SUFFIX}"))
}

/// A recorded request holds the model, the messages, and the tool schemas,
/// and the answer holds what the model answered, with the time each took
/// (`RECORD-whole`). The log says the recording began (`context.started`).
#[test]
fn a_recording_holds_the_whole_request_and_answer() {
    let scratch = Scratch::new("recording-whole");
    let folder = scratch.join("contexts");
    let (recorder, kept) = begin(&folder);
    let wire = Recording::new(
        Arc::new(Recorded::answering(200, reply_body())),
        recorder.sink(),
    );
    let answered =
        futures::executor::block_on(wire.post(request())).expect("the answer comes back");
    assert_eq!(answered.status, 200);

    let lines = lines(&file(&folder));
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert_eq!(line["request"]["model"], "llama3");
    assert_eq!(line["request"]["messages"][0]["content"], "hi");
    assert_eq!(line["request"]["tools"][0]["function"]["name"], "read");
    assert_eq!(line["reply"]["status"], 200);
    assert_eq!(
        line["reply"]["body"]["choices"][0]["message"]["content"],
        "hello"
    );
    assert!(line["ms"].is_u64(), "{line}");
    assert!(line["at"].is_string(), "{line}");
    assert_eq!(kept.last()["event"], "context.started");
}

/// A recording holds no header, secret, token, password, or key
/// (`RECORD-whole`).
#[test]
fn a_recording_holds_no_header_or_secret() {
    let scratch = Scratch::new("recording-clean");
    let folder = scratch.join("contexts");
    let (recorder, _kept) = begin(&folder);
    let wire = Recording::new(
        Arc::new(Recorded::answering(200, reply_body())),
        recorder.sink(),
    );
    let _ = futures::executor::block_on(wire.post(request())).expect("the answer comes back");

    let text = std::fs::read_to_string(file(&folder)).expect("the recording is there");
    assert!(!text.contains("SECRET"), "{text}");
    assert!(!text.contains("authorization"), "{text}");
    assert!(!text.contains("Bearer"), "{text}");
    let line = &lines(&file(&folder))[0];
    assert!(line.get("headers").is_none(), "{line}");
}

/// A streamed request is recorded too, whole, once (`RECORD-whole`).
#[test]
fn a_streamed_request_is_recorded_once() {
    let scratch = Scratch::new("recording-streamed");
    let folder = scratch.join("contexts");
    let (recorder, _kept) = begin(&folder);
    let wire = Recording::new(
        Arc::new(Recorded::answering(200, reply_body())),
        recorder.sink(),
    );
    let seen = std::sync::Mutex::new(Vec::new());
    let line = |said: &str| seen.lock().expect("the lock").push(said.to_owned());
    let _ = futures::executor::block_on(wire.post_lines(request(), &line))
        .expect("the answer comes back");

    let lines = lines(&file(&folder));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["reply"]["status"], 200);
}

/// Each run gets its own file, numbered on from the recordings already there
/// (`RECORD-flag`).
#[test]
fn each_run_gets_its_own_numbered_file() {
    let scratch = Scratch::new("recording-numbered");
    let folder = scratch.join("contexts");
    let (first, _kept) = begin(&folder);
    drop(first);
    let (second, _kept) = begin(&folder);
    drop(second);
    assert_eq!(
        Scratch::names(&folder),
        [
            format!("000001.{RECORD_SUFFIX}"),
            format!("000002.{RECORD_SUFFIX}")
        ]
    );
}

/// The recording's folder is open to the person's account alone
/// (`RECORD-folder`).
#[test]
fn the_recording_folder_is_open_to_the_persons_account_alone() {
    let scratch = Scratch::new("recording-private");
    let folder = scratch.join("contexts");
    let (_recorder, _kept) = begin(&folder);
    assert_eq!(thread_flow_system::is_private(&folder).ok(), Some(true));
}
