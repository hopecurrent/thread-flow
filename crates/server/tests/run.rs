// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The composition root, as far as it can be tested without a listener:
//! the exit status for each command line, and every way the start fails
//! before anything listens. No test here binds a port or starts a host.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

mod common;

use common::{Scratch, WAIT, capture, within};
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc;
use std::thread;
use thread_flow_ports::host::Model;
use thread_flow_protocol::{Fault, Part};
use thread_flow_server::args::{HELP, Options, VERSION};
use thread_flow_server::http::{Seen, TOKEN_BYTES_LEAST};
use thread_flow_server::log::{FileSlot, LOG_FOLDER, Level, Trace};
use thread_flow_server::run::{
    BAD_COMMAND_LINE, CANNOT_START, STORE, TOKEN_FILE, card_maker_needs, keep_token, log_fault,
    log_seen, main, model_for_the_run, new_token, start,
};
use thread_flow_service::resources::CharacterSpec;
use thread_flow_system::is_private;

/// A port for options that must never get as far as listening.
const NEVER_BOUND: u16 = 47_321;

fn words(line: &[&str]) -> Vec<String> {
    line.iter().map(|word| (*word).to_owned()).collect()
}

/// `main` with nothing in the environment, bounded.
fn main_with(line: &[&str]) -> ExitCode {
    let line = words(line);
    within("main", move || main(&line, &|_| None))
}

/// An exit status has no equality, so two are compared as they print.
fn assert_status(got: ExitCode, expected: ExitCode) {
    assert_eq!(format!("{got:?}"), format!("{expected:?}"));
}

/// A fixture place holding the design-loop weave, built once for this
/// process, so a test needs no weave in the tree (`WEAVE-builtin`).
fn design_loop_place() -> PathBuf {
    static PLACE: OnceLock<PathBuf> = OnceLock::new();
    PLACE
        .get_or_init(|| {
            let root =
                std::env::temp_dir().join(format!("thread-flow-run-weave-{}", std::process::id()));
            thread_flow_testkit::scaffold::design_loop_place(&root)
        })
        .clone()
}

fn options(data: PathBuf) -> Options {
    Options {
        port: NEVER_BOUND,
        design_loop: Some(design_loop_place()),
        ..Options::with_defaults(data)
    }
}

/// `start`, bounded: it must fail, since nothing here may listen.
fn start_fails(options: Options) -> String {
    within("start", move || start(&options, &FileSlot::default())).expect_err("the start must fail")
}

// The constants.

/// The data folder holds `thread-flow.sqlite` (`PROG-data-folder`).
#[test]
fn the_store_is_named_thread_flow_sqlite() {
    assert_eq!(STORE, "thread-flow.sqlite");
}

/// A command line the server cannot read ends with 2, naming the option it refused
/// (`PROG-exit`).
#[test]
fn a_bad_command_line_exits_with_2() {
    assert_eq!(BAD_COMMAND_LINE, 2);
}

/// A start that cannot happen ends with 3 and one line naming what it could not do
/// (`PROG-exit`).
#[test]
fn a_failed_start_exits_with_3() {
    assert_eq!(CANNOT_START, 3);
}

#[test]
fn the_help_names_every_exit_status() {
    assert!(HELP.contains(&format!("{BAD_COMMAND_LINE} for a bad command line")));
    assert!(HELP.contains(&format!("{CANNOT_START} when the\nserver cannot start")));
}

// log.

fn fault(card: Option<u64>) -> Fault {
    Fault {
        at: String::from("2026-11-22T10:00:00Z"),
        part: Part::Host,
        card,
        text: String::from("Connection error."),
    }
}

#[test]
fn log_fault_names_the_part_and_the_card_as_an_error_and_keeps_the_words_out() {
    let kept = capture(Level::Info, Trace::WithNetwork);
    log_fault(&fault(Some(4)));
    let lines = kept.read();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["level"], "ERROR");
    assert_eq!(lines[0]["event"], "fault");
    assert_eq!(lines[0]["in"], "host");
    assert_eq!(lines[0]["card"], 4);
    assert_eq!(lines[0]["text"], Value::Null);
}

#[test]
fn log_fault_gives_the_words_only_to_a_verbose_log() {
    let kept = capture(Level::Verbose, Trace::WithNetwork);
    log_fault(&fault(None));
    let lines = kept.read();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["card"], Value::Null);
    assert_eq!(lines[0]["text"], "Connection error.");
}

// The host's news.

#[test]
fn a_stream_that_opens_and_closes_is_two_lines_with_the_screen_and_the_count() {
    let kept = capture(Level::Info, Trace::WithNetwork);
    let screen = Some(String::from("s1"));
    log_seen(&Seen::Opened {
        screen: screen.clone(),
        open: 2,
    });
    log_seen(&Seen::Closed { screen, open: 1 });
    let lines = kept.read();
    assert_eq!(lines[0]["event"], "protocol.stream.opened");
    assert_eq!(lines[0]["target"], "protocol");
    assert_eq!(lines[0]["screen"], "s1");
    assert_eq!(lines[0]["open"], 2);
    assert_eq!(lines[1]["event"], "protocol.stream.closed");
    assert_eq!(lines[1]["open"], 1);
}

#[test]
fn a_stream_refused_is_a_warning() {
    let kept = capture(Level::Warn, Trace::WithNetwork);
    log_seen(&Seen::Full);
    assert_eq!(kept.read()[0]["event"], "protocol.stream.refused");
}

#[test]
fn a_request_served_is_a_network_line_and_only_with_the_network_trace() {
    let served = Seen::Served {
        method: String::from("POST"),
        path: String::from("/intent"),
        status: 202,
        ms: 3,
    };
    let kept = capture(Level::Info, Trace::WithNetwork);
    log_seen(&served);
    let lines = kept.read();
    assert_eq!(lines[0]["event"], "net.request.served");
    assert_eq!(lines[0]["http.request.method"], "POST");
    assert_eq!(lines[0]["url.path"], "/intent");
    assert_eq!(lines[0]["http.response.status_code"], 202);
    assert_eq!(lines[0]["ms"], 3);
    drop(kept);
    let kept = capture(Level::Verbose, Trace::Events);
    log_seen(&served);
    assert!(kept.lines().is_empty());
}

// main.

/// Help ends with 0 (`PROG-exit`).
#[test]
fn main_exits_with_success_for_help() {
    assert_status(main_with(&["--help"]), ExitCode::SUCCESS);
}

#[test]
fn main_exits_with_success_for_version() {
    assert_status(main_with(&["--version"]), ExitCode::SUCCESS);
}

#[test]
fn main_exits_with_2_for_an_unknown_option() {
    assert_status(main_with(&["--bogus"]), ExitCode::from(BAD_COMMAND_LINE));
}

#[test]
fn main_exits_with_2_for_an_option_without_its_value() {
    assert_status(main_with(&["--port"]), ExitCode::from(BAD_COMMAND_LINE));
}

#[test]
fn main_exits_with_2_for_a_bad_port() {
    assert_status(
        main_with(&["--data", "/unused", "--port", "0"]),
        ExitCode::from(BAD_COMMAND_LINE),
    );
}

/// The server reads the model's name from `--model`, and without it from
/// `THREAD_FLOW_MODEL` (`PROG-env`).
#[test]
fn main_reads_the_model_from_the_environment_it_is_handed() {
    let scratch = Scratch::new("run-main-env");
    let data = scratch.join("data").display().to_string();
    let line = words(&["--data", &data]);
    let status = within("main", move || {
        main(&line, &|name| {
            (name == "THREAD_FLOW_MODEL").then(|| String::from("not-a-model"))
        })
    });
    assert_status(status, ExitCode::from(BAD_COMMAND_LINE));
    assert!(
        !scratch.join("data").exists(),
        "a bad command line made a folder"
    );
}

/// The model a run uses comes from the options, else the data folder's `env`
/// file, else the person's default character, so a core the shell starts
/// without a name still has the one the workspace runs (`PROG-env-file`,
/// `CHAR-model`).
#[test]
fn the_runs_model_is_the_options_then_the_files_then_the_characters() {
    let named = Model {
        provider: String::from("ollama"),
        model: String::from("named"),
    };
    let from_the_file =
        |name: &str| (name == "THREAD_FLOW_MODEL").then(|| String::from("openrouter/from-file"));
    let character = a_character("llamacpp", "the-character");
    assert_eq!(
        model_for_the_run(Some(&named), &from_the_file, Some(&character)).expect("a model"),
        Some(named.clone())
    );
    assert_eq!(
        model_for_the_run(None, &from_the_file, Some(&character)).expect("a model"),
        Some(Model {
            provider: String::from("openrouter"),
            model: String::from("from-file"),
        })
    );
    assert_eq!(
        model_for_the_run(None, &|_| None, Some(&character)).expect("a model"),
        Some(Model {
            provider: String::from("llamacpp"),
            model: String::from("the-character"),
        })
    );
}

#[test]
fn the_runs_model_with_nothing_named_is_none() {
    assert_eq!(
        model_for_the_run(None, &|_| None, None).expect("no model"),
        None
    );
}

#[test]
fn an_empty_name_in_the_file_is_no_name() {
    let empty = |name: &str| (name == "THREAD_FLOW_MODEL").then(String::new);
    assert_eq!(
        model_for_the_run(None, &empty, None).expect("no model"),
        None
    );
}

#[test]
fn a_name_in_the_file_that_is_not_provider_model_is_refused() {
    let nonsense = |name: &str| (name == "THREAD_FLOW_MODEL").then(|| String::from("nonsense"));
    let why = model_for_the_run(None, &nonsense, None).expect_err("a refused name");
    assert_eq!(why, "the model \"nonsense\" is not PROVIDER/MODEL");
}

/// A card maker's run needs its own instructions, its eight tool schemas, and
/// room for its answer, so the least it needs is more than the answer's room
/// alone; the number is counted, never hard-coded (`DOOR-context`).
#[test]
fn a_card_makers_run_needs_more_than_room_for_its_answer() {
    let needs = card_maker_needs();

    assert!(
        needs > thread_flow_service::context::ANSWER_TOKENS,
        "the instructions and tools count for nothing: {needs}"
    );
}

/// A character as the store keeps one, for the model its runs use.
fn a_character(provider: &str, model: &str) -> CharacterSpec {
    serde_json::from_value(serde_json::json!({
        "id": "example",
        "name": "Example",
        "provider": provider,
        "model": model,
        "prompt": "say what is true",
    }))
    .expect("a character")
}

#[test]
fn main_exits_with_3_when_the_data_folder_cannot_be_made() {
    let scratch = Scratch::new("run-main-data");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let data = scratch.join("file/data").display().to_string();
    let port = NEVER_BOUND.to_string();
    assert_status(
        main_with(&["--data", &data, "--port", &port]),
        ExitCode::from(CANNOT_START),
    );
}

// start: every failure before anything listens.

#[test]
fn start_fails_when_the_data_folder_cannot_be_made() {
    let scratch = Scratch::new("run-start-data");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let why = start_fails(options(scratch.join("file/data")));
    assert!(why.starts_with("the data folder: "), "{why}");
}

#[test]
fn a_start_that_fails_on_the_data_folder_leaves_nothing_behind() {
    let scratch = Scratch::new("run-start-data-clean");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    start_fails(options(scratch.join("file/data")));
    assert_eq!(Scratch::names(scratch.path()), ["file"]);
}

#[test]
fn start_fails_when_the_working_folder_cannot_be_made() {
    let scratch = Scratch::new("run-start-folder");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let mut options = options(scratch.join("data"));
    options.folder = Some(scratch.join("file/work"));
    let why = start_fails(options);
    assert!(why.starts_with("the working folder: "), "{why}");
}

#[test]
fn a_start_that_fails_on_the_working_folder_makes_no_store() {
    let scratch = Scratch::new("run-start-folder-clean");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let mut options = options(scratch.join("data"));
    options.folder = Some(scratch.join("file/work"));
    start_fails(options);
    assert!(!scratch.join("data").join(STORE).exists());
}

/// The server refuses to start when it cannot open persistence (`PROG-one-writer`).
#[test]
fn start_fails_when_the_store_cannot_be_opened() {
    let scratch = Scratch::new("run-start-store");
    fs::create_dir_all(scratch.join("data").join(STORE)).expect("the folder can be made");
    let why = start_fails(options(scratch.join("data")));
    assert!(why.starts_with("the store: "), "{why}");
}

/// The server refuses to start when it cannot write the audit file (`PROG-one-writer`).
#[test]
fn start_fails_when_the_audit_file_cannot_be_written() {
    let scratch = Scratch::new("run-start-audit");
    fs::create_dir_all(
        scratch
            .join("data")
            .join(thread_flow_service::sessions::AUDIT),
    )
    .expect("the folder can be made");
    let why = start_fails(options(scratch.join("data")));
    assert!(why.starts_with("the audit file: "), "{why}");
}

/// The data folder holds `work/` unless `--folder` names another (`PROG-data-folder`).
#[test]
fn a_start_makes_the_working_folder_inside_the_data_folder_when_none_is_named() {
    let scratch = Scratch::new("run-start-work");
    // The start stops at the audit file, after the folders are made.
    fs::create_dir_all(
        scratch
            .join("data")
            .join(thread_flow_service::sessions::AUDIT),
    )
    .expect("the folder can be made");
    start_fails(options(scratch.join("data")));
    assert!(scratch.join("data/work").is_dir());
}

// The program itself, for what it prints. Each run ends at once: none of
// these command lines gets as far as a start.

struct Ran {
    status: Option<i32>,
    out: String,
    err: String,
}

/// Runs the built program with an empty environment, bounded: it is killed
/// when it has not ended within the wait.
fn run_program(line: &[&str]) -> Ran {
    let mut child = Command::new(env!("CARGO_BIN_EXE_thread-flow-hub"))
        .args(line)
        .env_clear()
        .env("THREAD_FLOW_DESIGN_LOOP", design_loop_place())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the built program starts");
    let mut out = child.stdout.take().expect("the output is piped");
    let mut err = child.stderr.take().expect("the errors are piped");
    let (done, texts) = mpsc::channel();
    thread::spawn(move || {
        let mut both = (String::new(), String::new());
        let read = out
            .read_to_string(&mut both.0)
            .and_then(|_| err.read_to_string(&mut both.1));
        // The test stopped waiting when this fails.
        let _ = done.send(read.map(|_| both));
    });
    let Ok(read) = texts.recv_timeout(WAIT) else {
        // It is ours to stop; one that is gone already is what we wanted.
        let _ = child.kill();
        let _ = child.wait();
        panic!("the program did not end within {WAIT:?}");
    };
    let (out, err) = read.expect("the program's output is text");
    let status = child.wait().expect("the program ended").code();
    Ran { status, out, err }
}

#[test]
fn the_program_prints_the_help_on_standard_output_and_exits_with_0() {
    let ran = run_program(&["--help"]);
    assert_eq!(ran.status, Some(0));
    assert_eq!(ran.out, format!("{HELP}\n"));
    assert_eq!(ran.err, "");
}

/// `--version` prints the program and its version, and reads no further
/// (`PROG-version`).
#[test]
fn the_program_prints_the_version_on_standard_output_and_exits_with_0() {
    let ran = run_program(&["-V"]);
    assert_eq!(ran.status, Some(0));
    assert_eq!(ran.out, format!("{VERSION}\n"));
    assert_eq!(ran.err, "");
}

#[test]
fn the_program_names_an_unknown_option_on_standard_error_and_exits_with_2() {
    let ran = run_program(&["--bogus"]);
    assert_eq!(ran.status, Some(i32::from(BAD_COMMAND_LINE)));
    assert_eq!(ran.out, "");
    assert!(
        ran.err
            .starts_with("thread-flow-hub: unknown option \"--bogus\""),
        "{}",
        ran.err
    );
    assert!(ran.err.ends_with('\n'));
}

#[test]
fn the_program_with_no_data_folder_and_no_home_exits_with_2() {
    // The environment is empty, so nothing names a data folder.
    let ran = run_program(&[]);
    assert_eq!(ran.status, Some(i32::from(BAD_COMMAND_LINE)));
    assert_eq!(ran.out, "");
    assert!(ran.err.starts_with("thread-flow-hub: "), "{}", ran.err);
}

#[test]
fn the_program_says_why_it_cannot_start_and_exits_with_3() {
    let scratch = Scratch::new("run-program-data");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let data = scratch.join("file/data").display().to_string();
    let ran = run_program(&["--data", &data, "--port", &NEVER_BOUND.to_string()]);
    assert_eq!(ran.status, Some(i32::from(CANNOT_START)));
    assert_eq!(ran.out, "");
    let lines: Vec<&str> = ran.err.lines().collect();
    assert_eq!(lines.len(), 2, "{}", ran.err);
    assert!(
        lines[1].starts_with("thread-flow-hub: the data folder: "),
        "{}",
        ran.err
    );
}

#[test]
fn the_program_logs_why_it_cannot_start_as_json_with_the_time() {
    let scratch = Scratch::new("run-program-log");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let data = scratch.join("file/data").display().to_string();
    let ran = run_program(&["--data", &data, "--port", &NEVER_BOUND.to_string()]);
    let first = ran.err.lines().next().expect("the program logged a line");
    let failed: Value = serde_json::from_str(first).expect("a line of the log is JSON");
    assert_eq!(failed["level"], "ERROR");
    assert_eq!(failed["event"], "note");
    let time = failed["timestamp"].as_str().expect("a line has its time");
    assert!(humantime::parse_rfc3339(time).is_ok(), "{time}");
    let text = failed["text"].as_str().expect("a note has its text");
    let said = ran.err.lines().nth(1).expect("the program said why");
    let why = said
        .strip_prefix("thread-flow-hub: ")
        .expect("the last line is for the person");
    assert_eq!(text, format!("cannot start: {why}"));
}

/// The lines of the log's file in `data`, each read as JSON.
fn kept_lines(data: &Path) -> Vec<Value> {
    let folder = data.join(LOG_FOLDER);
    let names = Scratch::names(&folder);
    assert_eq!(names.len(), 1, "one file for today: {names:?}");
    fs::read_to_string(folder.join(&names[0]))
        .expect("the log's file is there")
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is one JSON object"))
        .collect()
}

#[test]
fn a_start_keeps_its_log_in_the_data_folder_from_its_first_line() {
    let scratch = Scratch::new("run-program-log-file");
    let data = scratch.join("data");
    // The start stops at the audit file, after the log's file is open.
    fs::create_dir_all(data.join(thread_flow_service::sessions::AUDIT)).expect("made");
    let text = data.display().to_string();
    let port = NEVER_BOUND.to_string();
    let ran = run_program(&["--data", &text, "--port", &port, "--log", "info"]);
    assert_eq!(ran.status, Some(i32::from(CANNOT_START)));
    let kept = kept_lines(&data);
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!(kept[0]["event"], "program.started");
    assert_eq!(kept[0]["log"], "info");
    assert_eq!(kept[0]["trace"], "events");
    assert_eq!(
        kept[0]["host"],
        Value::Null,
        "the model host is part of the program"
    );
    assert_eq!(kept[0]["token"], "made");
    assert_eq!(kept[1]["level"], "ERROR");
    let text = kept[1]["text"].as_str().expect("a note has its text");
    assert!(text.starts_with("cannot start: the audit file: "), "{text}");
    let first = ran
        .err
        .lines()
        .next()
        .expect("standard error has the lines too");
    let first: Value = serde_json::from_str(first).expect("a line of the log is JSON");
    assert_eq!(first, kept[0]);
}

#[test]
fn a_start_with_no_level_named_keeps_only_its_errors_and_warnings() {
    let scratch = Scratch::new("run-program-log-default");
    let data = scratch.join("data");
    fs::create_dir_all(data.join(thread_flow_service::sessions::AUDIT)).expect("made");
    let text = data.display().to_string();
    run_program(&["--data", &text, "--port", &NEVER_BOUND.to_string()]);
    let kept = kept_lines(&data);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0]["level"], "ERROR");
}

#[test]
fn a_start_adds_to_the_log_file_an_earlier_start_left() {
    let scratch = Scratch::new("run-program-log-again");
    let data = scratch.join("data");
    fs::create_dir_all(data.join(thread_flow_service::sessions::AUDIT)).expect("made");
    let text = data.display().to_string();
    let port = NEVER_BOUND.to_string();
    (0..2).for_each(|_| {
        run_program(&["--data", &text, "--port", &port, "--log", "info"]);
    });
    let started = kept_lines(&data)
        .into_iter()
        .filter(|line| line["event"] == "program.started")
        .count();
    assert_eq!(started, 2);
}

#[test]
fn start_fails_when_the_logs_folder_cannot_be_made() {
    let scratch = Scratch::new("run-start-log-file");
    fs::create_dir_all(scratch.join("data")).expect("the folder can be made");
    fs::write(scratch.join("data").join(LOG_FOLDER), b"x").expect("a file in its place");
    let why = start_fails(options(scratch.join("data")));
    assert!(why.starts_with("the log's folder: "), "{why}");
}

#[test]
fn the_program_logs_nothing_for_a_bad_command_line() {
    let ran = run_program(&["--bogus"]);
    assert_eq!(ran.err.lines().count(), 1, "{}", ran.err);
}

// The protocol's token.

#[test]
fn the_token_file_is_named_protocol_token() {
    assert_eq!(TOKEN_FILE, "protocol.token");
}

/// A token is 32 random bytes in hex, made at each start (`PROG-token`).
#[test]
fn a_new_token_is_64_lowercase_hex_characters() {
    let token = new_token().expect("the system gives randomness");
    assert_eq!(token.len(), 64, "{token}");
    assert!(
        token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "{token}"
    );
}

#[test]
fn a_new_token_is_long_enough_for_the_protocol() {
    let token = new_token().expect("the system gives randomness");
    assert!(token.len() >= TOKEN_BYTES_LEAST);
}

#[test]
fn two_new_tokens_differ() {
    let first = new_token().expect("the system gives randomness");
    let second = new_token().expect("the system gives randomness");
    assert_ne!(first, second);
}

#[test]
fn a_new_token_is_not_one_byte_repeated() {
    let token = new_token().expect("the system gives randomness");
    assert_ne!(token, token[..2].repeat(32));
}

#[test]
fn keep_token_writes_exactly_the_token() {
    let scratch = Scratch::new("run-token-write");
    keep_token(&scratch.join(TOKEN_FILE), "the-token").expect("the token is kept");
    assert_eq!(
        fs::read(scratch.join(TOKEN_FILE)).expect("the file is there"),
        b"the-token"
    );
}

#[test]
fn keep_token_replaces_an_older_longer_file() {
    let scratch = Scratch::new("run-token-replace");
    fs::write(scratch.join(TOKEN_FILE), b"an older token, which is longer").expect("written");
    keep_token(&scratch.join(TOKEN_FILE), "new").expect("the token is kept");
    assert_eq!(
        fs::read(scratch.join(TOKEN_FILE)).expect("the file is there"),
        b"new"
    );
    assert_eq!(Scratch::names(scratch.path()), [TOKEN_FILE]);
}

#[test]
fn keep_token_fails_when_the_folder_is_missing() {
    let scratch = Scratch::new("run-token-no-folder");
    assert!(keep_token(&scratch.join("missing").join(TOKEN_FILE), "t").is_err());
    assert!(!scratch.join("missing").exists());
}

#[test]
fn keep_token_fails_when_a_folder_has_the_files_name() {
    let scratch = Scratch::new("run-token-folder");
    fs::create_dir(scratch.join(TOKEN_FILE)).expect("the folder can be made");
    assert!(keep_token(&scratch.join(TOKEN_FILE), "t").is_err());
}

// Who may read the token's file (`PROG-token`): this account alone, as the
// system part says (`thread_flow_system::is_private`).

#[test]
fn a_new_token_file_is_for_the_persons_account_alone() {
    let scratch = Scratch::new("run-token-private");
    keep_token(&scratch.join(TOKEN_FILE), "t").expect("the token is kept");
    assert_eq!(is_private(&scratch.join(TOKEN_FILE)).ok(), Some(true));
}

#[test]
fn an_older_files_wider_rights_do_not_stay() {
    let scratch = Scratch::new("run-token-private-older");
    let file = scratch.join(TOKEN_FILE);
    fs::write(&file, b"older").expect("the file is written as any file is");
    let before = is_private(&file).ok();
    keep_token(&file, "t").expect("the token is kept");
    assert_eq!((before, is_private(&file).ok()), (Some(false), Some(true)));
}

#[test]
fn an_older_read_only_file_is_replaced() {
    let scratch = Scratch::new("run-token-read-only");
    let file = scratch.join(TOKEN_FILE);
    fs::write(&file, b"older").expect("the file can be written");
    let mut rights = fs::metadata(&file).expect("its rights").permissions();
    rights.set_readonly(true);
    fs::set_permissions(&file, rights).expect("made read-only");
    keep_token(&file, "newer").expect("the token is kept");
    assert_eq!(fs::read(&file).expect("the file is there"), b"newer");
}

/// The token comes from the data folder's `protocol.token`, or from
/// `THREAD_FLOW_TOKEN` when it is long enough (`PROG-env`).
#[test]
fn main_exits_with_2_for_a_token_in_the_environment_that_is_too_short() {
    let scratch = Scratch::new("run-main-token");
    let data = scratch.join("data").display().to_string();
    let line = words(&["--data", &data]);
    let status = within("main", move || {
        main(&line, &|name| {
            (name == "THREAD_FLOW_TOKEN").then(|| String::from("short"))
        })
    });
    assert_status(status, ExitCode::from(BAD_COMMAND_LINE));
    assert!(
        !scratch.join("data").exists(),
        "a bad command line made a folder"
    );
}

// start with a sandbox: every failure before anything listens.

/// A data folder in which the token's file cannot be written, so a start
/// that gets past the host's set-up still fails before it listens, and
/// these tests bind no port whatever the program does.
fn data_that_stops_the_start(scratch: &Scratch) -> PathBuf {
    let data = scratch.join("data");
    fs::create_dir_all(data.join(TOKEN_FILE)).expect("the folder can be made");
    data
}

/// A file of the host's with nothing in it.
fn empty_file(scratch: &Scratch, name: &str) -> PathBuf {
    let file = scratch.join(name);
    fs::create_dir_all(file.parent().expect("the file is in a folder")).expect("made");
    fs::write(&file, b"").expect("the file can be written");
    file
}

/// Options for a start with scripts in a sandbox where everything named
/// exists: the system's shell stands in for Node. The shell's token is
/// given, so the start reaches the runner before it would listen.
fn sandboxed(scratch: &Scratch) -> Options {
    let mut options = options(scratch.join("data"));
    // A program every system here has on its `PATH`.
    options.node = String::from("sh");
    options.sandbox = Some(empty_file(scratch, "runtime/cli.js"));
    options.token = Some(String::from("a-token-the-shell-chose-0123456789abcdef"));
    options
}

#[test]
fn a_start_with_the_shells_token_keeps_no_token_of_its_own() {
    let scratch = Scratch::new("run-start-shell-token");
    // A port this test holds, so the start fails when it tries to listen,
    // and a data folder where the token's file cannot be written.
    let held = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = held.local_addr().expect("its address").port();
    let mut options = options(data_that_stops_the_start(&scratch));
    options.port = port;
    options.token = Some(String::from("a-token-the-shell-chose-0123456789abcdef"));
    let why = start_fails(options);
    assert!(
        why.starts_with(&format!("port {port} on this device: ")),
        "{why}"
    );
}

#[test]
fn a_start_with_no_token_given_keeps_its_own_before_it_listens() {
    let scratch = Scratch::new("run-start-own-token");
    let held = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let mut options = options(data_that_stops_the_start(&scratch));
    options.port = held.local_addr().expect("its address").port();
    let why = start_fails(options);
    assert!(why.starts_with("the token's file: "), "{why}");
}

#[test]
fn a_sandboxed_start_fails_when_the_node_program_is_not_on_this_device() {
    let scratch = Scratch::new("run-sandbox-node");
    let mut options = sandboxed(&scratch);
    options.node = String::from("no-such-node-for-the-thread-flow-tests");
    let why = start_fails(options);
    assert_eq!(
        why,
        "the Node program \"no-such-node-for-the-thread-flow-tests\" is not on this device"
    );
}

#[test]
fn a_sandboxed_start_fails_when_the_sandbox_runtime_does_not_exist() {
    let scratch = Scratch::new("run-sandbox-runtime");
    let mut options = sandboxed(&scratch);
    options.sandbox = Some(scratch.join("runtime/missing.js"));
    let why = start_fails(options);
    assert!(why.starts_with("the sandbox runtime: "), "{why}");
}

/// A sandboxed start where everything named exists makes its runner, which
/// looks for `stol` under the data folder (`PROG-script-stol`), and goes on
/// until it would listen.
#[test]
fn a_sandboxed_start_with_everything_here_goes_on_to_the_port() {
    let scratch = Scratch::new("run-sandbox-whole");
    let held = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = held.local_addr().expect("its address").port();
    let mut options = sandboxed(&scratch);
    options.port = port;
    let why = start_fails(options);
    assert!(
        why.starts_with(&format!("port {port} on this device: ")),
        "{why}"
    );
}

/// The log of a start over `data` that a port already taken stops, after
/// the store has opened and the token is kept.
fn started_on_a_taken_port(data: &Path) -> Vec<Value> {
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = taken.local_addr().expect("its address").port().to_string();
    let text = data.display().to_string();
    let ran = run_program(&["--data", &text, "--port", &port, "--log", "info"]);
    assert_eq!(ran.status, Some(i32::from(CANNOT_START)));
    kept_lines(data)
}

#[test]
fn the_tokens_line_names_its_file_apart_from_the_line_that_wrote_it() {
    let scratch = Scratch::new("run-program-token-line");
    let data = scratch.join("data");
    let kept = started_on_a_taken_port(&data);
    let token = kept
        .iter()
        .find(|line| line["event"] == "protocol.token.kept")
        .expect("the token's line");
    assert_eq!(
        (
            token["file"].as_str().map(|file| file.ends_with(".rs")),
            &token["token_file"]
        ),
        (Some(true), &Value::String(String::from("protocol.token"))),
        "{token}"
    );
}

/// A data folder holding a store an older build wrote: the store the kept
/// tape `first-session` started from, at shape 3.
fn data_with_an_older_store(scratch: &Scratch) -> PathBuf {
    let data = scratch.join("data");
    fs::create_dir_all(&data).expect("the data folder");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tapes/first-session/start.sqlite"),
        data.join("thread-flow.sqlite"),
    )
    .expect("an older store");
    data
}

#[test]
fn a_start_on_an_older_store_brings_it_forward_keeps_its_copy_and_says_so() {
    let scratch = Scratch::new("run-program-older-store");
    let data = data_with_an_older_store(&scratch);
    let migrated = started_on_a_taken_port(&data)
        .into_iter()
        .find(|line| line["event"] == "store.migrated")
        .expect("the log says the store came forward");
    assert_eq!(
        (
            &migrated["from"],
            &migrated["to"],
            &migrated["backup"],
            data.join("thread-flow.sqlite.shape-3").exists()
        ),
        (
            &Value::from(3),
            &Value::from(thread_flow_persistence::shape::SHAPE),
            &Value::from("thread-flow.sqlite.shape-3"),
            true
        )
    );
}

#[test]
fn migrate_brings_an_older_store_forward_and_keeps_its_copy() {
    let scratch = Scratch::new("run-program-migrate");
    let data = data_with_an_older_store(&scratch);
    let text = data.display().to_string();
    let ran = run_program(&["--data", &text, "--migrate"]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(
        ran.out.contains(&format!(
            "came forward from shape 3 to shape {}",
            thread_flow_persistence::shape::SHAPE
        )) && data.join("thread-flow.sqlite.shape-3").exists(),
        "{}",
        ran.out
    );
}

#[test]
fn migrate_twice_says_the_store_is_at_the_newest_shape() {
    let scratch = Scratch::new("run-program-migrate-twice");
    let data = data_with_an_older_store(&scratch);
    let text = data.display().to_string();
    run_program(&["--data", &text, "--migrate"]);
    let again = run_program(&["--data", &text, "--migrate"]);
    assert!(
        again.out.contains(&format!(
            "holds shape {}, the newest",
            thread_flow_persistence::shape::SHAPE
        )),
        "{}",
        again.out
    );
}
