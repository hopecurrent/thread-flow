// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The kept weave, its jobs, and its threading (`WALK-weave`, `WALK-jobs`,
//! `WALK-threading`), and the weave run by the real `stol` with the command
//! and a stand-in for the model's wire (`WALK-tests-stol`). The tests that
//! need `stol` are ignored by default: they want the binary `cargo xtask
//! stol` fetches, in the data folder `THREAD_FLOW_STOL_DATA` names.

mod common;

use common::{Host, Scratch, host_says, request, tilde, weave_folder};
use serde_json::{Value, json};
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use thread_flow_walk::form::{Fact, Form, wanted};
use thread_flow_walk::job::jobs;

/// A kept file of the weave's folder, as JSON.
fn kept(name: &str) -> Value {
    let text = std::fs::read_to_string(weave_folder().join(name)).expect("the kept file");
    serde_json::from_str(&text).expect("the kept file is JSON")
}

#[test]
fn walk_weave_the_kept_weave_has_six_states_and_the_one_command() {
    let weave = kept("walk-through.stol.json");
    let states = weave["state"].as_object().expect("the states");
    assert_eq!(
        (
            states.keys().map(String::as_str).collect::<Vec<_>>(),
            weave["start"].clone(),
            weave["state"]["reading"]["take"].clone(),
            weave["state"]["asking"]["rests"].clone(),
            weave["state"]["gathered"]["rests"].clone(),
            weave["state"]["stopped"]["rests"].clone(),
            weave["state"]["broken"]["rests"].clone(),
        ),
        (
            vec![
                "asking", "broken", "deciding", "gathered", "reading", "stopped"
            ],
            json!("reading"),
            json!("walk"),
            json!("returned"),
            json!("finished"),
            json!("finished"),
            json!("failed"),
        )
    );
}

/// `WALK-jobs`: the two kept jobs, each with what it is for and its facts.
#[test]
fn walk_jobs_the_kept_jobs_add_a_folder_and_add_a_weave() {
    let kept = jobs(&weave_folder().join("jobs").to_string_lossy()).expect("the kept jobs read");
    let fact = |name: &str, question: &str, description: &str, example: &str, form: Form| Fact {
        name: name.to_owned(),
        question: question.to_owned(),
        description: description.to_owned(),
        example: example.to_owned(),
        form,
        optional: false,
    };
    let weave = Form::File {
        suffix: String::from(".stol.json"),
    };
    assert_eq!(
        kept.iter()
            .map(|job| (
                job.name.as_str(),
                job.purpose.as_str(),
                wanted(&job.wanted).expect("its facts read"),
                job.confirm.clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                "add-a-folder",
                "Add a folder Thread Flow works in.",
                vec![
                    fact(
                        "path",
                        "Which folder? For example ~/work.",
                        "The folder Thread Flow works in.",
                        "~/work",
                        Form::Folder
                    ),
                    fact(
                        "name",
                        "What do you want to call the folder at {path}?",
                        "What to call the folder in Thread Flow.",
                        "Work",
                        Form::Text
                    ),
                ],
                None
            ),
            (
                "add-a-weave",
                "Add a weave Thread Flow runs.",
                vec![
                    fact(
                        "file",
                        "Which file holds the weave? For example ~/work/tiny.stol.json.",
                        "The file that holds the weave.",
                        "~/work/tiny.stol.json",
                        weave
                    ),
                    fact(
                        "name",
                        "What do you want to call the weave at {file}?",
                        "What to call the weave in Thread Flow.",
                        "Tiny",
                        Form::Text
                    ),
                ],
                None
            ),
        ]
    );
}

#[test]
fn walk_threading_the_kept_threading_names_the_weave_and_a_port_and_nothing_else() {
    assert_eq!(
        kept("walk-through.json"),
        json!({"weave": "walk-through.stol.json", "port": 4517})
    );
}

/// The kept leaf `walk`, a `sh` script. A test runs it by `sh`, as a
/// `stol` runs a leaf file on a system that starts no script by its name
/// (Windows), and as its first line asks on every other.
fn leaf() -> PathBuf {
    weave_folder().join("leaves").join("walk")
}

/// `WALK-threading`: the leaf hands the command the kept folder of jobs, or
/// the folder the variable names. A record with only a statement shows it:
/// with the kept jobs the command goes on to need the model. A folder that
/// is not there is under a scratch folder, so it is a path of this system
/// that no `sh` writes again (Git's `sh` on Windows writes `/nowhere` as a
/// place under its own folder).
#[rstest::rstest]
#[case::the_kept_jobs(
    None,
    "walk: no key for the model: OPENROUTER_API_KEY is not set, and reading an answer needs the model\n"
)]
#[case::the_folder_the_variable_names(
    Some("HERE/nowhere/jobs"),
    "walk: the jobs' folder HERE/nowhere/jobs: "
)]
fn walk_threading_the_leaf_beside_the_weave_runs_the_command_with_the_jobs(
    #[case] jobs: Option<&str>,
    #[case] says: &str,
) {
    let scratch = Scratch::new("leaf-jobs");
    let jobs = jobs.map(|jobs| scratch.here(jobs));
    let mut leaf = Command::new("sh")
        .arg(leaf())
        .env("THREAD_FLOW_WALK", env!("CARGO_BIN_EXE_thread-flow-walk"))
        .env_remove("THREAD_FLOW_WALK_JOBS")
        .env_remove("OPENROUTER_API_KEY")
        .envs(jobs.map(|jobs| ("THREAD_FLOW_WALK_JOBS", jobs)))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the leaf runs");
    leaf.stdin
        .take()
        .expect("its standard input")
        .write_all(br#"{"statement": "add a weave"}"#)
        .expect("the record is written");
    let output = leaf.wait_with_output().expect("the leaf ends");
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(1));
    assert!(said.starts_with(&scratch.here(says)), "{said}");
}

#[test]
fn walk_threading_the_leaf_says_what_to_run_when_the_command_is_not_built() {
    let output = Command::new("sh")
        .arg(leaf())
        .env("THREAD_FLOW_WALK", "/nowhere/thread-flow-walk")
        .stdin(Stdio::null())
        .output()
        .expect("the leaf runs");
    assert_eq!(
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned()
        ),
        (
            Some(127),
            String::from(
                "walk: /nowhere/thread-flow-walk is not built: run weaves/walk-through/run.sh\n"
            )
        )
    );
}

/// The `stol` binary `cargo xtask stol` kept.
fn stol() -> PathBuf {
    let data = std::env::var("THREAD_FLOW_STOL_DATA").expect("THREAD_FLOW_STOL_DATA");
    thread_flow_server::stol::built(Path::new(&data))
        .expect("a pin")
        .path
}

/// Runs `stol` with `words` in the weave's folder: its status and all it
/// said.
fn stol_says(words: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(stol())
        .args(words)
        .current_dir(weave_folder())
        .output()
        .expect("stol runs");
    (
        output.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

/// `WALK-weave`: the real `stol check` finds no fault and no warning, in the
/// weave and with its threading.
#[rstest::rstest]
#[case::the_weave(&["check", "walk-through.stol.json"])]
#[case::with_its_threading(&["check", "--host", "walk-through.json"])]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn walk_weave_the_real_stol_finds_no_fault(#[case] words: &[&str]) {
    assert_eq!(stol_says(words), (Some(0), String::new()));
}

/// `WALK-weave`: the real `stol test` passes every case, and the cases take
/// every way out.
#[test]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn walk_weave_the_real_stol_passes_every_case_and_every_way_out_is_taken() {
    let (code, said) = stol_says(&["test", "cases"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("was taken\n6 passed, 0 failed"), "{said}");
}

/// The weave run by the real `stol` from the kept threading, at a port of
/// the test's own, with the command and a stand-in for the model's host.
struct Running {
    child: Child,
    port: u16,
}

impl Running {
    /// Starts the weave with `home` as the home folder of the command.
    fn start(host: &Host, home: &Scratch) -> Running {
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("a free port")
            .port();
        let child = Command::new(stol())
            .args(["--host", "walk-through.json", "--port", &port.to_string()])
            .current_dir(weave_folder())
            .env("THREAD_FLOW_WALK", env!("CARGO_BIN_EXE_thread-flow-walk"))
            .env("OPENROUTER_API_KEY", "sk-test")
            .env("THREAD_FLOW_WALK_BASE", &host.base)
            .env("HOME", home.root())
            .env_remove("THREAD_FLOW_WALK_JOBS")
            .env_remove("THREAD_FLOW_WALK_FOLDERS")
            .env_remove("STOL_TOKEN")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("stol starts");
        let running = Running { child, port };
        let until = Instant::now() + Duration::from_secs(30);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() < until, "stol did not listen");
            std::thread::sleep(Duration::from_millis(50));
        }
        running
    }

    /// Posts `record`, as a card's send does, and answers its id.
    fn post(&self, record: &Value) -> String {
        let (status, answer) = request(self.port, "POST", "/records", Some(record));
        assert_eq!(status / 100, 2, "{answer}");
        answer["id"].as_str().expect("an id").to_owned()
    }

    /// Patches the person's `answer`, as Thread Flow does (`WEAVE-answer`).
    fn answer(&self, id: &str, answer: &str) {
        let (status, said) = request(
            self.port,
            "PATCH",
            &format!("/records/{id}"),
            Some(&json!({"answer": answer, "answered": true})),
        );
        assert_eq!(status / 100, 2, "{said}");
    }

    /// The record once it rests: how its state rests by the kept weave, and
    /// its fields. A record in `asking` whose answer the command has not
    /// read yet is not at rest.
    fn rests(&self, id: &str) -> (Value, Value) {
        let weave = kept("walk-through.stol.json");
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            let (_, held) = request(self.port, "GET", &format!("/records/{id}"), None);
            let rests = &weave["state"][held["state"].as_str().unwrap_or("")]["rests"];
            if rests.is_string() && held["record"]["answered"] == json!(false) {
                return (rests.clone(), held["record"].clone());
            }
            assert!(Instant::now() < until, "the record did not rest: {held}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// What a card shows of a record at rest.
fn shown((rests, record): &(Value, Value)) -> Value {
    json!([
        rests,
        record["question"],
        record["said"],
        record["have"],
        record["complete"],
        record["cost"]["calls"],
    ])
}

/// `WALK-tests-stol`: the real `stol` runs the kept weave from the kept
/// threading. A record with only a statement is posted, as a card sends
/// one; the model chooses its job and reads the same words for the file;
/// each answer is patched as Thread Flow would; the record rests `returned`
/// with each question and `finished` with both facts. The home is a scratch
/// folder with two weaves' files on its desktop.
#[test]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn walk_tests_stol_the_real_stol_walks_a_statement_to_finished() {
    let home = Scratch::new("stol");
    let tiny = home.file("Desktop/tiny.stol.json", "{}");
    let other = home.file("Desktop/loop.stol.json", "{}");
    let host = Host::answering(
        [
            r#"{"job": "add-a-weave", "slots": {"file": {"in": "desktop"}, "name": null}}"#,
            r#"{"slots": {"file": null}, "say": "Two are there."}"#,
            r#"{"slots": {"file": "~/Desktop/loop.stol.json", "name": null}}"#,
            r#"{"slots": {"file": "~/Desktop/tiny.stol.json", "name": null}}"#,
            r#"{"slots": {"file": null, "name": "Tiny"}}"#,
        ]
        .map(|reply| (200, host_says(reply)))
        .to_vec(),
    );
    let weave = Running::start(&host, &home);

    let id = weave.post(&json!({"statement": "add the weave on my desktop"}));
    let first = weave.rests(&id);
    weave.answer(&id, "the first one");
    let second = weave.rests(&id);
    weave.answer(&id, "no, the other one");
    let third = weave.rests(&id);
    weave.answer(&id, "call it Tiny");
    let last = weave.rests(&id);

    assert_eq!(
        [shown(&first), shown(&second), shown(&third), shown(&last)],
        [
            json!([
                "returned",
                "I found loop.stol.json and tiny.stol.json on your desktop. Which one?",
                "Two are there.",
                {},
                false,
                2
            ]),
            json!(["returned", format!("What do you want to call the weave at {}?", tilde("Desktop/loop.stol.json")), null, {"file": other}, false, 3]),
            json!(["returned", format!("What do you want to call the weave at {}?", tilde("Desktop/tiny.stol.json")), null, {"file": tiny}, false, 4]),
            json!(["finished", null, null, {"file": tiny, "name": "Tiny"}, true, 5]),
        ]
    );
    assert_eq!(
        (last.1["cost"]["dollars"].clone(), host.heard().len()),
        (json!(0.000_092_88), 5)
    );
}

/// `WALK-tests-stol`, `WALK-stop`: a person who stops ends the record at
/// rest, not complete, with what was given.
#[test]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn walk_tests_stol_the_real_stol_rests_a_stopped_walk_not_complete() {
    let home = Scratch::new("stol-stop");
    let host = Host::answering(vec![
        (200, host_says(r#"{"job": "add-a-weave", "slots": {}}"#)),
        (200, host_says(r#"{"stop": true}"#)),
    ]);
    let weave = Running::start(&host, &home);

    let id = weave.post(&json!({"statement": "add a weave"}));
    weave.rests(&id);
    weave.answer(&id, "never mind, leave it");
    let last = weave.rests(&id);

    assert_eq!(
        (shown(&last), last.1["stopped"].clone()),
        (
            json!([
                "finished",
                null,
                "You stopped this. Nothing was done with what you gave.",
                {},
                false,
                2
            ]),
            json!(true)
        )
    );
}
