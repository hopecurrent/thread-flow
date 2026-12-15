// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The command as a process (`WALK-command`): the record on standard
//! input, the record on standard output, and its exit status. The model's
//! host is a stand-in on loopback, and no test holds a real key.

mod common;

use common::{Host, Scratch, host_says, walk, walk_bytes};
use serde_json::{Value, json};
use std::sync::Arc;
use thread_flow_inference::Recorded;
use thread_flow_walk::settings::Settings;

/// A record that wants one file and one name, with `more` laid over it.
fn record(more: &Value) -> String {
    let mut record = json!({"wanted": [
        {"name": "file", "question": "Which file holds the weave? Give its full path.", "form": "file", "suffix": ".stol.json"},
        {"name": "name", "question": "What do you want to call it?", "form": "text"},
    ]});
    record
        .as_object_mut()
        .expect("an object")
        .extend(more.as_object().expect("an object").clone());
    record.to_string()
}

#[test]
fn walk_command_the_first_run_prints_the_record_with_the_first_question_and_needs_no_key() {
    let ended = walk(&record(&json!({})), &[], &[]);
    assert_eq!((ended.code, ended.err.as_str()), (Some(0), ""));
    assert_eq!(
        (
            ended.record()["asked"].clone(),
            ended.record()["complete"].clone(),
            ended.out.lines().count()
        ),
        (json!("file"), json!(false), 1)
    );
}

#[test]
fn walk_command_a_file_on_this_device_is_taken_by_fixed_text() {
    let scratch = Scratch::new("fixed");
    let file = scratch.file("tiny.stol.json", "{}");
    let ended = walk(
        &record(&json!({"asked": "file", "answered": true, "answer": file})),
        &[],
        &[],
    );
    assert_eq!(ended.code, Some(0));
    assert_eq!(ended.record()["have"], json!({"file": file}));
}

#[test]
fn walk_command_a_folder_is_not_a_file_so_fixed_text_does_not_take_it() {
    let scratch = Scratch::new("folder");
    let inside = scratch.file("tiny.stol.json", "{}");
    let folder = inside.trim_end_matches("/tiny.stol.json");
    let ended = walk(
        &json!({
            "wanted": [{"name": "file", "question": "Which file?", "form": "file"}],
            "asked": "file", "answered": true, "answer": folder,
        })
        .to_string(),
        &[],
        &[],
    );
    assert_eq!(
        (ended.code, ended.err.as_str()),
        (
            Some(1),
            "walk: no key for the model: OPENROUTER_API_KEY is not set, and this answer needs the model\n"
        )
    );
}

#[test]
fn walk_command_an_answer_is_read_by_the_model_over_http_with_the_key_from_the_environment() {
    let scratch = Scratch::new("model");
    let file = scratch.file("tiny.stol.json", "{}");
    let host = Host::answering(vec![(200, host_says(&json!({"value": file}).to_string()))]);
    let ended = walk(
        &record(
            &json!({"asked": "file", "answered": true, "answer": format!("it is {file}, I think")}),
        ),
        &[],
        &[
            ("OPENROUTER_API_KEY", "sk-test"),
            ("THREAD_FLOW_WALK_BASE", &host.base),
        ],
    );
    let heard = host.heard();
    assert_eq!((ended.code, ended.err.as_str()), (Some(0), ""));
    assert_eq!(
        (
            ended.record()["have"].clone(),
            ended.record()["cost"]["calls"].clone(),
            heard.len()
        ),
        (json!({"file": file}), json!(1), 1)
    );
    let (head, body) = heard.first().expect("one request");
    assert!(head.starts_with("POST /chat/completions "), "{head}");
    assert!(
        head.to_lowercase()
            .contains("authorization: bearer sk-test"),
        "{head}"
    );
    assert!(body.contains("deepseek/deepseek-v4-flash"), "{body}");
}

#[test]
fn walk_command_a_refused_answer_still_prints_a_record_and_exits_zero() {
    let host = Host::answering(vec![(
        200,
        host_says(r#"{"value": null, "say": "Give the full path."}"#),
    )]);
    let ended = walk(
        &record(&json!({"asked": "file", "answered": true, "answer": "the tiny one"})),
        &[],
        &[
            ("OPENROUTER_API_KEY", "sk-test"),
            ("THREAD_FLOW_WALK_BASE", &host.base),
        ],
    );
    assert_eq!(
        (
            ended.code,
            ended.record()["said"].clone(),
            ended.record()["asked"].clone()
        ),
        (Some(0), json!("Give the full path."), json!("file"))
    );
}

#[test]
fn walk_key_an_answer_that_needs_the_model_exits_one_and_prints_no_record() {
    let ended = walk(
        &record(&json!({"asked": "file", "answered": true, "answer": "the tiny one"})),
        &[],
        &[],
    );
    assert_eq!(
        (ended.code, ended.out.as_str(), ended.err.as_str()),
        (
            Some(1),
            "",
            "walk: no key for the model: OPENROUTER_API_KEY is not set, and this answer needs the model\n"
        )
    );
}

#[test]
fn walk_key_an_empty_key_is_no_key() {
    let ended = walk(
        &record(&json!({"asked": "file", "answered": true, "answer": "the tiny one"})),
        &[],
        &[("OPENROUTER_API_KEY", "")],
    );
    assert_eq!(ended.code, Some(1));
}

#[test]
fn walk_retry_a_host_that_answers_busy_is_asked_three_times_and_the_command_exits_one() {
    let host = Host::answering(vec![(503, String::from("busy"))]);
    let ended = walk(
        &record(&json!({"asked": "file", "answered": true, "answer": "the tiny one"})),
        &[],
        &[
            ("OPENROUTER_API_KEY", "sk-test"),
            ("THREAD_FLOW_WALK_BASE", &host.base),
        ],
    );
    assert_eq!(
        (
            ended.code,
            ended.out.as_str(),
            ended.err.as_str(),
            host.heard().len()
        ),
        (
            Some(1),
            "",
            "walk: the model's wire, after 3 tries: the host answered 503: busy\n",
            3
        )
    );
}

#[test]
fn walk_retry_a_host_that_cannot_be_reached_fails_the_command() {
    let ended = walk(
        &record(&json!({"asked": "file", "answered": true, "answer": "the tiny one"})),
        &[],
        &[
            ("OPENROUTER_API_KEY", "sk-test"),
            ("THREAD_FLOW_WALK_BASE", "http://127.0.0.1:1"),
        ],
    );
    assert_eq!(ended.code, Some(1));
    assert!(
        ended.err.starts_with(
            "walk: the model's wire, after 3 tries: the request to the model's host: "
        ),
        "{}",
        ended.err
    );
}

#[test]
fn walk_command_a_record_that_is_not_json_exits_one() {
    let ended = walk("not a record", &[], &[]);
    assert_eq!((ended.code, ended.out.as_str()), (Some(1), ""));
    assert!(
        ended
            .err
            .starts_with("walk: the record on standard input is not JSON: "),
        "{}",
        ended.err
    );
}

#[test]
fn walk_job_a_record_with_no_facts_is_walked_through_the_job_the_command_is_given() {
    let scratch = Scratch::new("job");
    let job = scratch.file(
        "job.json",
        r#"{"wanted": [{"name": "port", "question": "Which port?", "form": "port"}]}"#,
    );
    let ended = walk(r#"{"statement": "open a port"}"#, &[&job], &[]);
    assert_eq!(
        (
            ended.code,
            ended.record()["question"].clone(),
            ended.record()["statement"].clone()
        ),
        (Some(0), json!("Which port?"), json!("open a port"))
    );
}

#[test]
fn walk_job_a_job_file_that_is_not_there_exits_one() {
    let ended = walk(
        r#"{"statement": "open a port"}"#,
        &["/nowhere/job.json"],
        &[],
    );
    assert_eq!(ended.code, Some(1));
    assert!(
        ended
            .err
            .starts_with("walk: the job's file /nowhere/job.json: "),
        "{}",
        ended.err
    );
}

#[test]
fn walk_job_a_job_file_that_is_not_json_exits_one() {
    let scratch = Scratch::new("bad-job");
    let job = scratch.file("job.json", "wanted: port");
    let ended = walk(r#"{"statement": "open a port"}"#, &[&job], &[]);
    assert_eq!(ended.code, Some(1));
    assert!(
        ended.err.starts_with("walk: the job's file is not JSON: "),
        "{}",
        ended.err
    );
}

#[test]
fn walk_command_a_record_that_is_not_text_exits_one() {
    let ended = walk_bytes(&[0xff, 0xfe], &[], &[]);
    assert_eq!(
        (ended.code, ended.out.as_str(), ended.err.as_str()),
        (
            Some(1),
            "",
            "walk: the record on standard input: stream did not contain valid UTF-8\n"
        )
    );
}

#[test]
fn walk_retry_an_answer_cut_short_is_asked_for_again_and_then_fails_the_command() {
    let host = Host::writing(vec![String::from(
        "HTTP/1.1 200 OK\r\ncontent-length: 400\r\nconnection: close\r\n\r\n{\"choices\"",
    )]);
    let ended = walk(
        &record(&json!({"asked": "file", "answered": true, "answer": "the tiny one"})),
        &[],
        &[
            ("OPENROUTER_API_KEY", "sk-test"),
            ("THREAD_FLOW_WALK_BASE", &host.base),
        ],
    );
    assert_eq!((ended.code, host.heard().len()), (Some(1), 3));
    assert!(
        ended
            .err
            .starts_with("walk: the model's wire, after 3 tries: the answer of the model's host: "),
        "{}",
        ended.err
    );
}

#[test]
fn walk_model_settings_that_name_no_profile_fail_the_command() {
    let mut settings = Settings::kept().expect("the kept settings");
    settings.profile = String::from("nowhere");
    let wire = Arc::new(Recorded::answering(200, ""));
    let ran = futures::executor::block_on(thread_flow_walk::command::run(
        &settings,
        &record(&json!({})),
        &[],
        &|_| None,
        wire,
    ));
    assert_eq!(
        ran,
        Err(String::from("the settings name no profile: nowhere"))
    );
}
