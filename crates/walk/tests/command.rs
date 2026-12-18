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

use common::walked::{fact, wanted};
use common::{Host, Scratch, host_says, tilde, walk, walk_bytes, walk_in};
use serde_json::{Value, json};
use std::sync::Arc;
use thread_flow_inference::Recorded;
use thread_flow_walk::settings::Settings;

/// A record that wants one file and one name, with `more` laid over it.
fn record(more: &Value) -> String {
    let mut record = json!({});
    record
        .as_object_mut()
        .expect("an object")
        .extend(more.as_object().expect("an object").clone());
    record["walk"]["wanted"] = wanted();
    record.to_string()
}

/// A record that was asked for the file and answered with `answer`.
fn answered(answer: &str) -> String {
    record(&json!({"walk": {"asked": "file"}, "answered": true, "answer": answer}))
}

#[test]
fn walk_command_the_first_run_prints_the_record_with_the_first_question_and_needs_no_key() {
    let ended = walk(&record(&json!({})), &[], &[]);
    assert_eq!((ended.code, ended.err.as_str()), (Some(0), ""));
    assert_eq!(
        (
            ended.record()["walk"]["asked"].clone(),
            ended.record()["complete"].clone(),
            ended.out.lines().count()
        ),
        (json!("file"), json!(false), 1)
    );
}

#[test]
fn walk_command_an_answer_is_read_by_the_model_over_http_with_the_key_from_the_environment() {
    let scratch = Scratch::new("model");
    let file = scratch.file("tiny.stol.json", "{}");
    let host = Host::answering(vec![(
        200,
        host_says(&json!({"slots": {"file": file}}).to_string()),
    )]);
    let ended = walk(
        &answered(&format!("it is {file}, I think")),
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

/// `folders`, each `HERE` in them the scratch folder, as one variable's
/// list of folders, joined as this system joins one.
fn listed(scratch: &Scratch, folders: &[&str]) -> String {
    std::env::join_paths(folders.iter().map(|folder| scratch.here(folder)))
        .expect("the folders can be listed")
        .to_string_lossy()
        .into_owned()
}

/// What a request's `body` handed the model beside the prompt.
fn handed(body: &str) -> String {
    let body: Value = serde_json::from_str(body).expect("the request is JSON");
    body["messages"][1]["content"]
        .as_str()
        .expect("the text")
        .to_owned()
}

/// `WALK-places`: the home and the folders Thread Flow works in come from
/// the environment, and what code found there is what the model is shown.
/// A list of folders is joined as this system joins one, and the model is
/// shown the text the request carries, not its JSON.
#[rstest::rstest]
#[case::the_home("HOME", &["HERE"], "desktop", &format!("  1. {}\n", tilde("Desktop/tiny.stol.json")))]
#[case::the_folders(
    "THREAD_FLOW_WALK_FOLDERS",
    &["/nowhere", "HERE/work"],
    "work",
    "  1. HERE/work/w.stol.json\n"
)]
fn walk_places_the_home_and_the_folders_come_from_the_environment(
    #[case] variable: &str,
    #[case] folders: &[&str],
    #[case] place: &str,
    #[case] shown: &str,
) {
    let scratch = Scratch::new("places");
    scratch.file("Desktop/tiny.stol.json", "{}");
    scratch.file("work/w.stol.json", "{}");
    let there = json!({"slots": {"file": {"in": place}}}).to_string();
    let host = Host::answering(vec![(200, host_says(&there))]);
    let ended = walk(
        &answered("the one there"),
        &[],
        &[
            ("OPENROUTER_API_KEY", "sk-test"),
            ("THREAD_FLOW_WALK_BASE", &host.base),
            (variable, &listed(&scratch, folders)),
        ],
    );
    let heard = host.heard();
    let handed = handed(&heard[1].1);
    assert_eq!((ended.code, heard.len()), (Some(0), 2));
    assert!(handed.contains(&scratch.here(shown)), "{handed}");
}

/// `WALK-places`: a home or a folder that is not an absolute path is none.
#[rstest::rstest]
#[case::a_home("HOME", "Desktop")]
#[case::a_folder("THREAD_FLOW_WALK_FOLDERS", "work:Desktop")]
fn walk_places_a_place_that_is_not_absolute_is_not_offered(
    #[case] variable: &str,
    #[case] value: &str,
) {
    let scratch = Scratch::new("places");
    scratch.file("Desktop/tiny.stol.json", "{}");
    let host = Host::answering(vec![(200, host_says("{}"))]);
    let ended = walk_in(
        scratch.root(),
        &answered("the one there"),
        &[
            ("OPENROUTER_API_KEY", "sk-test"),
            ("THREAD_FLOW_WALK_BASE", &host.base),
            (variable, value),
        ],
    );
    let heard = host.heard();
    assert_eq!((ended.code, heard.len()), (Some(0), 1));
    assert!(!heard[0].1.contains("Places: "), "{}", heard[0].1);
}

#[test]
fn walk_command_a_refused_answer_still_prints_a_record_and_exits_zero() {
    let host = Host::answering(vec![(
        200,
        host_says(r#"{"slots": {"file": null}, "say": "Give the full path."}"#),
    )]);
    let ended = walk(
        &answered("the tiny one"),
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
            ended.record()["walk"]["asked"].clone()
        ),
        (Some(0), json!("Give the full path."), json!("file"))
    );
}

#[test]
fn walk_key_an_answer_that_needs_the_model_exits_one_and_prints_no_record() {
    let ended = walk(&answered("the tiny one"), &[], &[]);
    assert_eq!(
        (ended.code, ended.out.as_str(), ended.err.as_str()),
        (
            Some(1),
            "",
            "walk: no key for the model: OPENROUTER_API_KEY is not set, and reading an answer needs the model\n"
        )
    );
}

#[test]
fn walk_key_an_empty_key_is_no_key() {
    let ended = walk(
        &answered("the tiny one"),
        &[],
        &[("OPENROUTER_API_KEY", "")],
    );
    assert_eq!(ended.code, Some(1));
}

#[test]
fn walk_retry_a_host_that_answers_busy_is_asked_three_times_and_the_command_exits_one() {
    let host = Host::answering(vec![(503, String::from("busy"))]);
    let ended = walk(
        &answered("the tiny one"),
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
        &answered("the tiny one"),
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

/// `WALK-jobs`, `WALK-choose`: the command's one argument is the folder of
/// jobs, and a record with only a statement is walked through the one the
/// model chooses.
#[test]
fn walk_choose_a_record_with_only_a_statement_is_walked_through_the_job_the_model_chooses() {
    let scratch = Scratch::new("jobs");
    scratch.file(
        "open-a-port.json",
        &json!({"for": "Open a port.", "wanted": [fact("port", "port", &json!({}))]}).to_string(),
    );
    let host = Host::answering(vec![(200, host_says(r#"{"job": "open-a-port"}"#))]);
    let ended = walk(
        r#"{"statement": "open a port"}"#,
        &[&scratch.root().to_string_lossy()],
        &[
            ("OPENROUTER_API_KEY", "sk-test"),
            ("THREAD_FLOW_WALK_BASE", &host.base),
        ],
    );
    assert_eq!(
        (
            ended.code,
            ended.record()["question"].clone(),
            ended.record()["statement"].clone(),
            ended.record()["walk"]["job"].clone(),
            host.heard().len(),
        ),
        (
            Some(0),
            json!("What port?"),
            json!("open a port"),
            json!("open-a-port"),
            1
        )
    );
}

#[test]
fn walk_jobs_a_folder_of_jobs_that_is_not_there_exits_one() {
    let ended = walk(r#"{"statement": "open a port"}"#, &["/nowhere/jobs"], &[]);
    assert_eq!(ended.code, Some(1));
    assert!(
        ended
            .err
            .starts_with("walk: the jobs' folder /nowhere/jobs: "),
        "{}",
        ended.err
    );
}

#[test]
fn walk_jobs_a_job_that_is_not_json_exits_one() {
    let scratch = Scratch::new("bad-job");
    scratch.file("job.json", "wanted: port");
    let ended = walk(
        r#"{"statement": "open a port"}"#,
        &[&scratch.root().to_string_lossy()],
        &[],
    );
    assert_eq!(ended.code, Some(1));
    assert!(
        ended.err.starts_with("walk: the job job: it is not JSON: "),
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
        &answered("the tiny one"),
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

/// `WALK-thinking`: the reasoning and the JSON mode are the settings' to
/// state; settings that state neither send neither.
#[test]
fn walk_thinking_settings_that_state_no_reasoning_and_no_json_mode_send_neither() {
    let mut settings = Settings::kept().expect("the kept settings");
    settings.reasoning = None;
    settings.json_object = false;
    let wire = Arc::new(Recorded::answering(
        200,
        &host_says(r#"{"slots": {"file": null}}"#),
    ));
    let ran = futures::executor::block_on(thread_flow_walk::command::run(
        &settings,
        &answered("the tiny one"),
        &[],
        &|name| (name == "OPENROUTER_API_KEY").then(|| String::from("sk-test")),
        wire.clone(),
    ));
    let body: Value = serde_json::from_str(&wire.sent()[0].body).expect("JSON");
    assert_eq!(
        (
            ran.is_ok(),
            body.get("reasoning"),
            body.get("response_format")
        ),
        (true, None, None)
    );
}
