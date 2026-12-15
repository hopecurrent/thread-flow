// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The folder of jobs (`WALK-jobs`): each file a job, read by name, and a
//! folder or a job that does not read refused by its place.

mod common;

use common::Scratch;
use rstest::rstest;
use serde_json::json;
use thread_flow_walk::job::{Job, jobs};

const JOB: &str = r#"{"for": "Add a thing.", "wanted": [{"name": "name", "question": "What name?", "description": "The name.", "example": "Tiny", "form": "text"}]}"#;

/// `WALK-jobs`: by name, and a file that does not end in `.json` passed
/// over.
#[test]
fn walk_jobs_a_folder_reads_as_its_jobs_by_name() {
    let folder = Scratch::new("jobs");
    folder.file("b-second.json", JOB);
    folder.file("a-first.json", JOB);
    folder.file("notes.txt", "not a job");
    let job = |name: &str| Job {
        name: name.to_owned(),
        purpose: String::from("Add a thing."),
        wanted: json!([{"name": "name", "question": "What name?", "description": "The name.", "example": "Tiny", "form": "text"}]),
        confirm: None,
    };
    assert_eq!(
        jobs(&folder.root().to_string_lossy()),
        Ok(vec![job("a-first"), job("b-second")])
    );
}

#[rstest]
#[case::not_json(
    "add.json",
    "not JSON",
    "the job add: it is not JSON: expected ident at line 1 column 2"
)]
#[case::no_purpose(
    "add.json",
    r#"{"wanted": []}"#,
    "the job add: `for` is 1 to 200 bytes on one line"
)]
#[case::an_empty_purpose(
    "add.json",
    r#"{"for": "", "wanted": []}"#,
    "the job add: `for` is 1 to 200 bytes on one line"
)]
#[case::a_purpose_of_two_lines(
    "add.json",
    r#"{"for": "a\nb", "wanted": []}"#,
    "the job add: `for` is 1 to 200 bytes on one line"
)]
#[case::a_long_purpose("add.json", &format!(r#"{{"for": "{}", "wanted": []}}"#, "f".repeat(201)), "the job add: `for` is 1 to 200 bytes on one line")]
#[case::no_facts(
    "add.json",
    r#"{"for": "Add."}"#,
    "the job add: `wanted` is a list of 1 to 20 facts"
)]
#[case::a_bad_fact(
    "add.json",
    r#"{"for": "Add.", "wanted": [{"name": "a"}]}"#,
    "the job add: `wanted[0]`: `question` is 1 to 300 bytes on one line"
)]
#[case::a_confirm_that_does_not_show_its_fact(
    "add.json",
    &JOB.replace("\"for\"", "\"confirm\": \"Go on?\", \"for\""),
    "the job add: `confirm` does not show {name}"
)]
#[case::a_long_name(&format!("{}.json", "n".repeat(65)), JOB, &format!("the job {}: its name is 1 to 64 bytes on one line", "n".repeat(65)))]
fn walk_jobs_a_job_that_does_not_read_is_refused_by_its_place(
    #[case] file: &str,
    #[case] text: &str,
    #[case] why: &str,
) {
    let folder = Scratch::new("bad-job");
    folder.file(file, text);
    assert_eq!(jobs(&folder.root().to_string_lossy()), Err(why.to_owned()));
}

#[rstest]
#[case::a_purpose(&format!(r#"{{"for": "{}", "wanted": [{{"name": "a", "question": "Q?", "description": "D.", "example": "E", "form": "text"}}]}}"#, "f".repeat(200)), "add.json")]
#[case::a_name(JOB, &format!("{}.json", "n".repeat(64)))]
fn walk_jobs_a_job_at_its_largest_sizes_is_read(#[case] text: &str, #[case] file: &str) {
    let folder = Scratch::new("large-job");
    folder.file(file, text);
    assert_eq!(
        jobs(&folder.root().to_string_lossy()).map(|jobs| jobs.len()),
        Ok(1)
    );
}

/// A folder of `count` jobs.
fn many(count: usize) -> Scratch {
    let folder = Scratch::new("many-jobs");
    (0..count)
        .map(|at| folder.file(&format!("job-{at:02}.json"), JOB))
        .count();
    folder
}

#[test]
fn walk_jobs_a_folder_of_twenty_jobs_is_read() {
    let folder = many(20);
    assert_eq!(
        jobs(&folder.root().to_string_lossy()).map(|jobs| jobs.len()),
        Ok(20)
    );
}

#[test]
fn walk_jobs_a_folder_of_more_than_twenty_jobs_is_refused() {
    let folder = many(21);
    assert_eq!(
        jobs(&folder.root().to_string_lossy()),
        Err(folder.here("the jobs' folder HERE holds more than 20 jobs"))
    );
}

#[test]
fn walk_jobs_a_folder_that_is_not_there_is_refused_by_its_name() {
    let got = jobs("/nowhere/jobs").expect_err("refused");
    assert!(got.starts_with("the jobs' folder /nowhere/jobs: "), "{got}");
}

/// `WALK-confirm`: a job that is hard to undo holds the question asked
/// before it.
#[test]
fn walk_confirm_a_job_keeps_its_question() {
    let folder = Scratch::new("confirm");
    folder.file(
        "add.json",
        &JOB.replace("\"for\"", "\"confirm\": \"Add {name}?\", \"for\""),
    );
    let read = jobs(&folder.root().to_string_lossy()).expect("the job reads");
    assert_eq!(read[0].confirm.as_deref(), Some("Add {name}?"));
}

/// `WALK-jobs`: what the jobs take to tell the model is capped.
#[rstest]
#[case::at_the_cap(8000, Ok(3))]
#[case::over_the_cap(
    8001,
    Err("the jobs' folder HERE takes more than 8000 bytes to tell the model")
)]
fn walk_jobs_jobs_over_the_bytes_of_one_message_are_refused(
    #[case] bytes: usize,
    #[case] read: Result<usize, &str>,
) {
    let folder = Scratch::new("wide-jobs");
    let job = |purpose: usize, choices: usize| {
        json!({"for": "f".repeat(purpose), "wanted": [
            {"name": "a", "question": "Q?", "description": "D.", "example": "E", "form": "one-of", "choices": vec!["c".repeat(100); choices]},
            {"name": "b", "question": "Q?", "description": "D.", "example": "E", "form": "one-of", "choices": vec!["c".repeat(100); choices]},
        ]})
        .to_string()
    };
    folder.file("a.json", &job(1, 17));
    folder.file("b.json", &job(1, 17));
    folder.file("c.json", &job(1, 2));
    let told = thread_flow_walk::read::jobs(
        &jobs(&folder.root().to_string_lossy()).expect("the jobs read"),
    )
    .len();
    folder.file("c.json", &job(1 + bytes - told, 2));
    assert_eq!(
        jobs(&folder.root().to_string_lossy()).map(|jobs| jobs.len()),
        read.map_err(|why| folder.here(why))
    );
}
