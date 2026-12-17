// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The program (`src/main.rs`, `specs/02-cli.md`, section 4):
//! each test runs the built program `thread-flow` as a new process, with the
//! two variables set or cleared by the test itself and standard input given,
//! and compares the whole of standard output, the whole of standard error, and
//! the exit status with the spec.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use thread_flow_domain::{
    commitment::{Move, Party, Terms, What},
    entry::{Change, Entry, Writer},
    graph::{Edge, TaskId},
    task::{Doer, DoneWhen},
    usage::{MicroUsd, ModelUse, Priced, Usage},
};
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::Store;

/// The help of `CLI-help`: the fenced block that follows the requirement in
/// the spec itself, taken at compile time.
fn help_block() -> &'static str {
    let spec = include_str!("../../../specs/02-cli.md");
    let from = spec.find("**`CLI-help`.**").expect("the requirement");
    let rest = &spec[from..];
    let open = rest.find("```text\n").expect("the block") + "```text\n".len();
    let body = &rest[open..];
    let close = body.find("\n```").expect("the end of the block");
    assert!(body.starts_with("thread-flow-cli records tasks"));
    &body[..close]
}

const OPTIONS_TAIL: &str = "; the options are --store, --as, --doer, --when, --limit, --help and --version; put -- before a text that starts with a dash";
const SUBCOMMANDS_TAIL: &str = "; the subcommands are add, link, promise, decline, release, withdraw, accept, reject, counter, done, show, next, usage and help";
const FROM_REQUESTED: &str =
    "from requested the doer may promise, decline or counter, and the requester may withdraw";
const FROM_COUNTERED: &str = "from countered the requester may accept or withdraw";
const FROM_PROMISED: &str =
    "from promised the doer may done or release, and the requester may withdraw";
const FROM_REPORTED: &str = "from reported-done the requester may accept or reject";
const NUMBER_TAIL: &str = "; a task number is digits only, such as 3";
const TOO_MANY_TAIL: &str = "; put a text of two or more words in quotes";
const BROKEN_TAIL: &str = "; no run can work until someone repairs the store; tell the person";

/// A store path no other test uses; the file is removed when this drops.
struct ScratchStore(PathBuf);

impl ScratchStore {
    fn new() -> ScratchStore {
        static SERIAL: AtomicUsize = AtomicUsize::new(0);
        let serial = SERIAL.fetch_add(1, Ordering::SeqCst);
        let file = format!("gt_main_{}_{serial}.db", std::process::id());
        let path = std::env::temp_dir().join(file);
        let _ = fs::remove_file(&path);
        ScratchStore(path)
    }

    fn path(&self) -> &str {
        self.0.to_str().expect("a path in text")
    }

    fn open(&self) -> SqliteStore {
        SqliteStore::open(&self.0).expect("open the store")
    }

    fn entries(&self) -> Vec<Entry> {
        self.open().entries().expect("read the entries")
    }

    /// The count of entries, with no file made when there is none.
    fn count(&self) -> usize {
        if self.0.exists() {
            self.entries().len()
        } else {
            0
        }
    }

    /// Appends an entry that no subcommand writes, as the person.
    fn put(&self, change: Change) {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        let entry = Entry {
            writer: Writer::Person,
            at,
            change,
        };
        self.open().append(&entry).expect("append the entry");
    }

    /// Appends `n` adds of the texts `t0`, `t1`, and on, for the person.
    fn fill(&self, n: usize) {
        self.fill_for("t", n, Doer::Person);
    }

    /// Appends `n` adds of the texts `PREFIX0`, `PREFIX1`, and on.
    fn fill_for(&self, prefix: &str, n: usize, doer: Doer) {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        let mut store = self.open();
        (0..n).into_iter().for_each(|i| {
            let change = add_change(&format!("{prefix}{i}"), DoneWhen::Person, doer.clone());
            let writer = Writer::Person;
            store
                .append(&Entry { writer, at, change })
                .expect("append the entry");
        });
    }
}

impl Drop for ScratchStore {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn terms(text: &str) -> Terms {
    Terms {
        what: What::new(text).expect("a good text"),
        by: None,
    }
}

fn add_change(text: &str, done_when: DoneWhen, doer: Doer) -> Change {
    Change::Add {
        terms: terms(text),
        done_when,
        doer,
    }
}

fn character_doer(name: &str) -> Doer {
    Doer::Character {
        model: name.to_string(),
    }
}

fn id(n: u64) -> TaskId {
    TaskId::numbered(n)
}

fn writer_of(who: &str) -> Writer {
    match who {
        "person" => Writer::Person,
        name => Writer::Character(name.to_string()),
    }
}

fn move_change(n: u64, by: Party, mv: Move) -> Change {
    Change::Make {
        task: id(n),
        by,
        mv,
    }
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// A word that is not text, as this system's words can be.
fn not_utf8() -> OsString {
    thread_flow_testkit::place::not_text("")
}

/// Runs the program with `args`, the two variables as given (cleared when
/// `None`), and `stdin` as the whole of standard input.
fn exec(
    args: &[OsString],
    store_var: Option<&OsStr>,
    as_var: Option<&OsStr>,
    stdin: &[u8],
) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_thread-flow-cli"));
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match store_var {
        Some(v) => cmd.env("THREAD_FLOW_STORE", v),
        None => cmd.env_remove("THREAD_FLOW_STORE"),
    };
    match as_var {
        Some(v) => cmd.env("THREAD_FLOW_AS", v),
        None => cmd.env_remove("THREAD_FLOW_AS"),
    };
    let mut child = cmd.spawn().expect("start the program");
    let mut pipe = child.stdin.take().expect("standard input");
    let _ = pipe.write_all(stdin);
    drop(pipe);
    child.wait_with_output().expect("wait for the program")
}

/// Runs the program with `args` and the two variables as given.
fn go(args: &[&str], store_var: Option<&str>, as_var: Option<&str>) -> Output {
    exec(
        &os(args),
        store_var.map(OsStr::new),
        as_var.map(OsStr::new),
        b"",
    )
}

/// Runs `args` as `who` against the store, with `stdin` given.
fn on_in(s: &ScratchStore, who: &str, args: &[&str], stdin: &[u8]) -> Output {
    let mut all = os(&["--store", s.path(), "--as", who]);
    all.extend(os(args));
    exec(&all, None, None, stdin)
}

fn on(s: &ScratchStore, who: &str, args: &[&str]) -> Output {
    on_in(s, who, args, b"")
}

/// Splits `who word word ...` into the caller and the arguments; `~` stands
/// for a space inside a word, and `''` for an empty word.
fn words(line: &str) -> Vec<String> {
    line.split(' ')
        .map(|w| {
            if w == "''" {
                String::new()
            } else {
                w.replace('~', " ")
            }
        })
        .collect()
}

/// Runs one line, as the first word, with the rest as the arguments.
fn step(s: &ScratchStore, line: &str) -> Output {
    let w = words(line);
    let args: Vec<&str> = w[1..].iter().map(String::as_str).collect();
    on(s, &w[0], &args)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("text on a stream")
}

fn check(o: &Output, status: i32, out: &str, err: &str) {
    assert_eq!(text(&o.stdout), out, "standard output");
    assert_eq!(text(&o.stderr), err, "standard error");
    assert_eq!(o.status.code(), Some(status), "exit status");
}

fn check_ok(o: &Output, out: &str) {
    check(o, 0, out, "");
}

fn check_fail(o: &Output, status: i32, msg: &str) {
    check(o, status, "", &format!("thread-flow-cli: {msg}\n"));
}

/// An error whose message holds the system's own REASON between `before` and
/// `after`.
fn check_reason(o: &Output, status: i32, before: &str, after: &str) {
    let e = text(&o.stderr);
    let start = format!("thread-flow-cli: {before}");
    let end = format!("{after}\n");
    assert!(e.starts_with(&start), "standard error was {e:?}");
    assert!(e.ends_with(&end), "standard error was {e:?}");
    assert!(e.len() > start.len() + end.len(), "no REASON in {e:?}");
    assert_eq!(e.matches('\n').count(), 1, "standard error was {e:?}");
    assert_eq!(text(&o.stdout), "");
    assert_eq!(o.status.code(), Some(status), "exit status");
}

fn lines(v: &[&str]) -> String {
    let mut s = v.join("\n");
    s.push('\n');
    s
}

/// A store with each line run as a step that must work.
fn fresh(seed: &[&str]) -> ScratchStore {
    let s = ScratchStore::new();
    seed.iter().for_each(|line| {
        let o = step(&s, line);
        assert_eq!(o.status.code(), Some(0), "seed {line}: {}", text(&o.stderr));
    });
    s
}

/// The line must fail with this exit status and message, and add no entry.
fn fails_on(s: &ScratchStore, line: &str, status: i32, msg: &str) {
    let before = s.count();
    check_fail(&step(s, line), status, msg);
    assert_eq!(s.count(), before, "an entry was added");
}

/// As `fails_on`, in a fresh store that the seed made.
fn bad_after(seed: &[&str], line: &str, status: i32, msg: &str) {
    fails_on(&fresh(seed), line, status, msg);
}

fn bad(line: &str, status: i32, msg: &str) {
    bad_after(&[], line, status, msg);
}

fn ok_on(s: &ScratchStore, line: &str, out: &str) {
    check_ok(&step(s, line), out);
}

/// What a run says that made this change: `CLI-says-what-changed`.
fn said(change: &Change, tasks_before: usize) -> String {
    match change {
        Change::Add { .. } => format!("task {tasks_before}: requested\n"),
        Change::Link { from, kind, to } => {
            let kind = if *kind == Edge::PartOf {
                "part-of"
            } else {
                "waits-on"
            };
            format!("task {}: {kind} {}\n", from.number(), to.number())
        }
        Change::Make { task, mv, .. } => {
            let state = match mv {
                Move::Promise | Move::Reject => "promised",
                Move::Decline => "declined",
                Move::Release => "released",
                Move::Withdraw => "withdrawn",
                Move::Accept => "accepted",
                Move::Counter | Move::ReportDone | Move::Ask => "no plain move",
            };
            format!("task {}: {state}\n", task.number())
        }
        Change::Counter { task, .. } => format!("task {}: countered\n", task.number()),
        Change::ReportDone { task, .. } => format!("task {}: reported-done\n", task.number()),
        other => panic!("no subcommand writes {other:?}"),
    }
}

/// Runs the line after the seed, and gives the one change it added, after
/// checking its writer, its time, and both streams and the exit status.
fn change_of(seed: &[&str], line: &str) -> Change {
    let s = fresh(seed);
    let all = s.entries();
    let before = all.len();
    let adds = all
        .iter()
        .filter(|e| matches!(e.change, Change::Add { .. }))
        .count();
    let t0 = SystemTime::now();
    let o = step(&s, line);
    let t1 = SystemTime::now();
    let all = s.entries();
    assert_eq!(all.len(), before + 1, "not one entry: {}", text(&o.stderr));
    let e = all.last().expect("an entry");
    check(&o, 0, &said(&e.change, adds), "");
    let caller = line.split(' ').next().expect("a caller");
    assert_eq!(e.writer, writer_of(caller));
    assert!(t0 <= e.at && e.at <= t1, "the time is not the clock's");
    e.change.clone()
}

/// What `show` prints for a task of the person at level 0 whose mark is
/// the person: `head` is the number and the text, as in `0: a`.
fn show_of(head: &str, state: &str, ready: &str, extra: &[&str]) -> String {
    let (task, state, ready) = (
        format!("task {head}"),
        format!("state: {state}"),
        format!("ready: {ready}"),
    );
    let mut all = vec![task.as_str(), state.as_str()];
    all.extend(["doer: person", "requester: person", "done when: person"]);
    all.extend(["level: 0", ready.as_str()]);
    all.extend_from_slice(extra);
    lines(&all)
}

/// The text of the first add in a store.
fn first_text(s: &ScratchStore) -> String {
    match &s.entries()[0].change {
        Change::Add { terms, .. } => terms.what.as_str().to_string(),
        other => panic!("not an add: {other:?}"),
    }
}

/// The text that `add -` makes of this standard input.
fn stdin_text(stdin: &[u8]) -> String {
    let s = ScratchStore::new();
    check_ok(
        &on_in(&s, "person", &["add", "-"], stdin),
        "task 0: requested\n",
    );
    first_text(&s)
}

fn stdin_fails(stdin: &[u8], msg: &str) {
    let s = ScratchStore::new();
    check_fail(&on_in(&s, "person", &["add", "-"], stdin), 2, msg);
    assert_eq!(s.count(), 0);
}

fn unknown_option(arg: &str) -> String {
    format!("\"{arg}\" is not an option{OPTIONS_TAIL}")
}

fn unknown_subcommand(arg: &str) -> String {
    format!("\"{arg}\" is not a subcommand{SUBCOMMANDS_TAIL}")
}

fn not_a_number(arg: &str) -> String {
    format!("\"{arg}\" is not a task number{NUMBER_TAIL}")
}

fn no_task(n: u64, last: u64) -> String {
    format!("there is no task {n}; the tasks are 0 to {last}")
}

fn help_text() -> String {
    format!(
        "{}
",
        help_block()
    )
}

// ---------------------------------------------------------------- CLI-help

#[test]
fn cli_help_the_long_option_prints_the_help() {
    check_ok(&go(&["--help"], None, None), &help_text());
}

#[test]
fn cli_help_the_short_option_prints_the_help() {
    check_ok(&go(&["-h"], None, None), &help_text());
}

#[test]
fn cli_help_the_subcommand_prints_the_help() {
    check_ok(&go(&["help"], None, None), &help_text());
}

#[test]
fn cli_help_has_47_lines() {
    let o = go(&["--help"], None, None);
    check_ok(&o, &help_text());
    assert_eq!(text(&o.stdout).lines().count(), 47);
}

#[test]
fn cli_help_opens_no_store() {
    let s = ScratchStore::new();
    check_ok(
        &go(&["--store", s.path(), "--help"], None, None),
        &help_text(),
    );
    assert!(!s.0.exists());
}

#[test]
fn cli_help_after_the_end_mark_is_no_option() {
    check_fail(
        &go(&["--", "--help"], None, None),
        2,
        &unknown_subcommand("--help"),
    );
}

#[test]
fn cli_help_as_an_options_value_is_no_option() {
    check_fail(
        &go(&["--store", "--help"], None, None),
        2,
        "no subcommand given; run thread-flow-cli --help",
    );
}

// ------------------------------------------------------------- CLI-version

#[test]
fn cli_version_the_long_option_prints_name_and_version() {
    check_ok(&go(&["--version"], None, None), &version_line());
}

#[test]
fn cli_version_the_short_option_prints_name_and_version() {
    check_ok(&go(&["-V"], None, None), &version_line());
}

#[test]
fn cli_version_opens_no_store() {
    let s = ScratchStore::new();
    let o = go(&["--store", s.path(), "--version"], None, None);
    check_ok(&o, &version_line());
    assert!(!s.0.exists());
}

#[test]
fn cli_version_after_the_end_mark_is_no_option() {
    check_fail(&go(&["--", "-V"], None, None), 2, &unknown_subcommand("-V"));
}

// ----------------------------------------------------------- CLI-no-subcommand

#[test]
fn cli_no_subcommand_with_no_argument() {
    let msg = "no subcommand given; run thread-flow-cli --help";
    check_fail(&go(&[], None, None), 2, msg);
}

#[test]
fn cli_no_subcommand_with_options_only() {
    let o = go(&["--store", "x", "--as", "person"], None, None);
    check_fail(&o, 2, "no subcommand given; run thread-flow-cli --help");
}

// --------------------------------------------------------------- CLI-order

#[test]
fn cli_order_help_beats_an_unknown_option() {
    check_ok(&go(&["--jsn", "--help"], None, None), &help_text());
}

#[test]
fn cli_order_help_beats_an_argument_that_is_not_utf8() {
    let o = exec(&[not_utf8(), OsString::from("-h")], None, None, b"");
    check_ok(&o, &help_text());
}

#[test]
fn cli_order_help_beats_an_unknown_subcommand() {
    check_ok(&go(&["promse", "--help"], None, None), &help_text());
}

#[test]
fn cli_order_the_help_subcommand_beats_what_follows_it() {
    check_ok(&go(&["help", "--jsn", "x", "y"], None, None), &help_text());
}

#[test]
fn cli_order_help_beats_version() {
    check_ok(&go(&["--version", "--help"], None, None), &help_text());
}

#[test]
fn cli_order_an_unknown_option_takes_no_value_before_help() {
    check_ok(&go(&["--jsn", "help"], None, None), &help_text());
}

#[test]
fn cli_order_version_beats_an_unknown_option() {
    check_ok(&go(&["--jsn", "--version"], None, None), &version_line());
}

#[test]
fn cli_order_version_beats_an_unknown_subcommand() {
    check_ok(&go(&["promse", "-V"], None, None), &version_line());
}

#[test]
fn cli_order_an_option_error_beats_a_subcommand_error() {
    check_fail(
        &go(&["--jsn", "promse"], None, None),
        2,
        &unknown_option("--jsn"),
    );
}

#[test]
fn cli_order_an_unknown_option_before_a_twice_option_comes_first() {
    let o = go(&["--jsn", "--doer", "a", "--doer", "b"], None, None);
    check_fail(&o, 2, &unknown_option("--jsn"));
}

#[test]
fn cli_order_a_twice_option_before_an_unknown_option_comes_first() {
    let o = go(&["--doer", "a", "--doer", "b", "--jsn"], None, None);
    check_fail(&o, 2, "--doer is given twice");
}

#[test]
fn cli_order_an_argument_that_is_not_utf8_before_an_unknown_option_comes_first() {
    let o = exec(&[not_utf8(), OsString::from("--jsn")], None, None, b"");
    check_fail(&o, 2, "an argument is not UTF-8");
}

#[test]
fn cli_order_an_argument_that_is_not_utf8_after_the_end_mark_beats_too_many_operands() {
    let args = [OsString::from("next"), OsString::from("--"), not_utf8()];
    check_fail(&exec(&args, None, None, b""), 2, "an argument is not UTF-8");
}

#[test]
fn cli_order_a_missing_value_beats_a_missing_subcommand() {
    let o = go(&["--doer"], None, None);
    check_fail(&o, 2, "--doer needs a value: --doer WHO");
}

#[test]
fn cli_order_an_unknown_subcommand_beats_an_option_that_does_not_go() {
    let o = go(&["promse", "--when", "soon"], None, None);
    check_fail(&o, 2, &unknown_subcommand("promse"));
}

#[test]
fn cli_order_a_missing_subcommand_beats_a_missing_store() {
    let o = go(&[], Some(""), Some(""));
    check_fail(&o, 2, "no subcommand given; run thread-flow-cli --help");
}

#[test]
fn cli_order_an_option_that_does_not_go_beats_a_missing_operand() {
    let o = go(&["promise", "--limit", "3"], None, None);
    check_fail(&o, 2, "--limit goes with next, not with promise");
}

#[test]
fn cli_order_a_bad_limit_before_a_bad_when_comes_first() {
    let o = go(&["next", "--limit", "0", "--when", "soon"], None, None);
    check_fail(&o, 2, "--limit takes a number from 1 to 1000, not \"0\"");
}

#[test]
fn cli_order_an_option_that_does_not_go_before_a_bad_limit_comes_first() {
    let o = go(&["next", "--when", "soon", "--limit", "0"], None, None);
    check_fail(&o, 2, "--when goes with add, not with next");
}

#[test]
fn cli_order_a_bad_number_beats_a_missing_text() {
    check_fail(
        &go(&["counter", "two"], None, None),
        2,
        &not_a_number("two"),
    );
}

#[test]
fn cli_order_a_bad_kind_of_link_beats_a_bad_second_number() {
    let o = go(&["link", "1", "blocks", "two"], None, None);
    check_fail(
        &o,
        2,
        "the kind of link is part-of or waits-on, not \"blocks\"",
    );
}

#[test]
fn cli_order_a_bad_value_beats_a_missing_store() {
    check_fail(
        &go(&["promise", "two"], None, None),
        2,
        &not_a_number("two"),
    );
}

#[test]
fn cli_order_a_missing_store_beats_a_missing_caller() {
    let msg = "no store given; give --store PATH or set THREAD_FLOW_STORE";
    check_fail(&go(&["next"], None, None), 2, msg);
}

#[test]
fn cli_order_a_missing_store_beats_a_bad_caller_name() {
    let o = go(&["--as", "my character", "next"], None, None);
    check_fail(
        &o,
        2,
        "no store given; give --store PATH or set THREAD_FLOW_STORE",
    );
}

#[test]
fn cli_order_a_missing_caller_beats_standard_input() {
    let o = exec(&os(&["--store", "x", "add", "-"]), None, None, &[0xff]);
    check_fail(
        &o,
        2,
        "no caller given; give --as WHO or set THREAD_FLOW_AS",
    );
}

#[test]
fn cli_order_a_bad_caller_name_beats_standard_input() {
    let args = os(&["--store", "x", "--as", "my character", "add", "-"]);
    let o = exec(&args, None, None, &[0xff]);
    check_fail(
        &o,
        2,
        "--as takes person or a name with no white space, not \"my character\"",
    );
}

#[test]
fn cli_order_standard_input_beats_a_store_that_does_not_open() {
    let dir = std::env::temp_dir();
    let dir = dir.to_str().expect("a path in text");
    let args = os(&["--store", dir, "--as", "person", "add", "-"]);
    check_fail(&exec(&args, None, None, b""), 2, "the text is empty");
}

#[test]
fn cli_order_a_broken_store_beats_a_task_that_does_not_exist() {
    let s = ScratchStore::new();
    s.put(move_change(0, Party::Performer, Move::Promise));
    let msg = format!("entry 0 of the store does not apply: there is no task 0{BROKEN_TAIL}");
    fails_on(&s, "person show 9", 3, &msg);
}

#[test]
fn cli_order_a_task_that_does_not_exist_beats_the_wrong_caller() {
    bad_after(
        &["person add --doer haiku x"],
        "person promise 4",
        1,
        &no_task(4, 0),
    );
}

#[test]
fn cli_order_the_wrong_caller_beats_a_move_that_does_not_apply() {
    let seed = ["person add --doer haiku x", "haiku promise 0"];
    let msg = "task 0 is haiku's to promise, and this run is as person; next --doer person lists the tasks that are yours";
    bad_after(&seed, "person promise 0", 1, msg);
}

#[test]
fn cli_order_a_link_to_a_missing_task_is_refused_as_no_such_task() {
    let msg = no_task(7, 1);
    bad_after(
        &["person add a", "person add b"],
        "person link 0 waits-on 7",
        1,
        &msg,
    );
}

// ---------------------------------------------------------------- CLI-shape

#[test]
fn cli_shape_the_subcommand_may_follow_options() {
    let s = ScratchStore::new();
    let o = on(&s, "person", &["--doer", "haiku", "add", "x"]);
    check_ok(&o, "task 0: requested\n");
}

#[test]
fn cli_shape_a_subcommand_in_capitals_is_unknown() {
    bad("person ADD x", 2, &unknown_subcommand("ADD"));
}

#[test]
fn cli_shape_a_dash_alone_is_no_subcommand() {
    bad("person -", 2, &unknown_subcommand("-"));
}

#[test]
fn cli_shape_the_end_mark_lets_a_subcommand_follow() {
    let o = on(&ScratchStore::new(), "person", &["--", "next"]);
    check(&o, 0, "", "thread-flow-cli: no task is ready\n");
}

// ------------------------------------------------------------ CLI-subcommands

#[test]
fn cli_subcommands_add_makes_a_task() {
    ok_on(&fresh(&[]), "person add milk", "task 0: requested\n");
}

#[test]
fn cli_subcommands_add_takes_the_doer_of_the_option() {
    let c = change_of(&[], "person add --doer haiku milk");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Person, character_doer("haiku"))
    );
}

#[test]
fn cli_subcommands_add_takes_the_person_without_a_doer_option() {
    let c = change_of(&[], "haiku add milk");
    assert_eq!(c, add_change("milk", DoneWhen::Person, Doer::Person));
}

#[test]
fn cli_subcommands_add_takes_the_person_as_a_doer_of_the_option() {
    let c = change_of(&[], "haiku add --doer person milk");
    assert_eq!(c, add_change("milk", DoneWhen::Person, Doer::Person));
}

#[test]
fn cli_subcommands_add_takes_the_mark_check() {
    let c = change_of(&[], "person add --when check milk");
    assert_eq!(c, add_change("milk", DoneWhen::Check, Doer::Person));
}

#[test]
fn cli_subcommands_add_takes_the_mark_larger_task() {
    let c = change_of(&[], "person add --when larger-task milk");
    assert_eq!(c, add_change("milk", DoneWhen::LargerTask, Doer::Person));
}

#[test]
fn cli_subcommands_add_takes_the_mark_person_by_default() {
    let c = change_of(&[], "person add milk");
    assert_eq!(c, add_change("milk", DoneWhen::Person, Doer::Person));
}

#[test]
fn cli_subcommands_add_lets_any_caller_add_for_any_doer() {
    let c = change_of(&[], "sonnet add --doer haiku milk");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Person, character_doer("haiku"))
    );
}

#[test]
fn cli_subcommands_link_part_of() {
    let s = fresh(&["person add a", "person add b"]);
    ok_on(&s, "person link 1 part-of 0", "task 1: part-of 0\n");
}

#[test]
fn cli_subcommands_link_waits_on() {
    let s = fresh(&["person add a", "person add b"]);
    ok_on(&s, "person link 1 waits-on 0", "task 1: waits-on 0\n");
}

#[test]
fn cli_subcommands_promise() {
    ok_on(
        &fresh(&["person add a"]),
        "person promise 0",
        "task 0: promised\n",
    );
}

#[test]
fn cli_subcommands_decline() {
    ok_on(
        &fresh(&["person add a"]),
        "person decline 0",
        "task 0: declined\n",
    );
}

#[test]
fn cli_subcommands_release() {
    let s = fresh(&["person add a", "person promise 0"]);
    ok_on(&s, "person release 0", "task 0: released\n");
}

#[test]
fn cli_subcommands_withdraw() {
    ok_on(
        &fresh(&["person add a"]),
        "person withdraw 0",
        "task 0: withdrawn\n",
    );
}

#[test]
fn cli_subcommands_accept() {
    let s = fresh(&["person add a", "person promise 0", "person done 0 r"]);
    ok_on(&s, "person accept 0", "task 0: accepted\n");
}

#[test]
fn cli_subcommands_reject() {
    let s = fresh(&["person add a", "person promise 0", "person done 0 r"]);
    ok_on(&s, "person reject 0", "task 0: promised\n");
}

#[test]
fn cli_subcommands_counter() {
    ok_on(
        &fresh(&["person add a"]),
        "person counter 0 other",
        "task 0: countered\n",
    );
}

#[test]
fn cli_subcommands_done() {
    let s = fresh(&["person add a", "person promise 0"]);
    ok_on(&s, "person done 0 result", "task 0: reported-done\n");
}

#[test]
fn cli_subcommands_show() {
    let want = show_of("0: a", "requested", "yes", &[]);
    ok_on(&fresh(&["person add a"]), "person show 0", &want);
}

#[test]
fn cli_subcommands_next() {
    ok_on(
        &fresh(&["person add a"]),
        "person next",
        "0 requested person: a\n",
    );
}

#[test]
fn cli_subcommands_help() {
    check_ok(&on(&ScratchStore::new(), "person", &["help"]), &help_text());
}

// -------------------------------------------------------------- CLI-entry

#[test]
fn cli_entry_add_adds_one_entry_with_no_time_due() {
    let c = change_of(&[], "haiku add --when check --doer sonnet milk");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Check, character_doer("sonnet"))
    );
}

#[test]
fn cli_entry_link_adds_a_link() {
    let c = change_of(&["person add a", "person add b"], "haiku link 1 waits-on 0");
    let want = Change::Link {
        from: id(1),
        kind: Edge::WaitsOn,
        to: id(0),
    };
    assert_eq!(c, want);
}

#[test]
fn cli_entry_link_part_of_adds_a_link_of_that_kind() {
    let c = change_of(&["person add a", "person add b"], "person link 1 part-of 0");
    let want = Change::Link {
        from: id(1),
        kind: Edge::PartOf,
        to: id(0),
    };
    assert_eq!(c, want);
}

#[test]
fn cli_entry_promise_is_a_move_by_the_doers_side() {
    let c = change_of(&["person add --doer haiku a"], "haiku promise 0");
    assert_eq!(c, move_change(0, Party::Performer, Move::Promise));
}

#[test]
fn cli_entry_decline_is_a_move_by_the_doers_side() {
    let c = change_of(&["person add a"], "person decline 0");
    assert_eq!(c, move_change(0, Party::Performer, Move::Decline));
}

#[test]
fn cli_entry_release_is_a_move_by_the_doers_side() {
    let c = change_of(&["person add a", "person promise 0"], "person release 0");
    assert_eq!(c, move_change(0, Party::Performer, Move::Release));
}

#[test]
fn cli_entry_withdraw_is_a_move_by_the_requesters_side() {
    let c = change_of(&["haiku add a"], "sonnet withdraw 0");
    assert_eq!(c, move_change(0, Party::Requester, Move::Withdraw));
}

#[test]
fn cli_entry_accept_is_a_move_by_the_requesters_side() {
    let seed = ["person add a", "person promise 0", "person done 0 r"];
    let c = change_of(&seed, "person accept 0");
    assert_eq!(c, move_change(0, Party::Requester, Move::Accept));
}

#[test]
fn cli_entry_reject_is_a_move_by_the_requesters_side() {
    let seed = ["person add a", "person promise 0", "person done 0 r"];
    let c = change_of(&seed, "person reject 0");
    assert_eq!(c, move_change(0, Party::Requester, Move::Reject));
}

#[test]
fn cli_entry_counter_holds_the_offer_with_no_time_due() {
    let c = change_of(&["person add a"], "person counter 0 other");
    let want = Change::Counter {
        task: id(0),
        offer: terms("other"),
    };
    assert_eq!(c, want);
}

#[test]
fn cli_entry_done_reports_done_with_its_result() {
    let c = change_of(
        &["person add a", "person promise 0"],
        "person done 0 finished",
    );
    let want = Change::ReportDone {
        task: id(0),
        result: What::new("finished").expect("a result"),
    };
    assert_eq!(c, want);
}

#[test]
fn cli_entry_the_writer_is_the_caller_from_the_variable() {
    let s = ScratchStore::new();
    let o = go(&["--store", s.path(), "add", "x"], None, Some("haiku"));
    check_ok(&o, "task 0: requested\n");
    assert_eq!(
        s.entries()[0].writer,
        Writer::Character("haiku".to_string())
    );
}

// ------------------------------------------------------ CLI-error-adds-nothing

#[test]
fn cli_error_adds_nothing_for_a_change_the_rules_refuse() {
    let s = fresh(&["person add a"]);
    fails_on(&s, "person promise 5", 1, &no_task(5, 0));
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_error_adds_nothing_for_a_move_that_does_not_apply() {
    let s = fresh(&["person add a"]);
    fails_on(
        &s,
        "person accept 0",
        1,
        &format!("task 0 is requested, so accept does not apply; {FROM_REQUESTED}"),
    );
}

#[test]
fn cli_error_adds_nothing_for_a_command_line_that_cannot_be_read() {
    let s = ScratchStore::new();
    check_fail(
        &on(&s, "person", &["promse", "0"]),
        2,
        &unknown_subcommand("promse"),
    );
    assert!(!s.0.exists());
}

// ------------------------------------------------------------ CLI-store-made

#[test]
fn cli_store_made_by_a_run_that_adds() {
    let s = ScratchStore::new();
    assert!(!s.0.exists());
    check_ok(&on(&s, "person", &["add", "x"]), "task 0: requested\n");
    assert_eq!(s.entries().len(), 1);
}

#[test]
fn cli_store_made_by_a_run_that_reads() {
    let s = ScratchStore::new();
    let msg = "there is no task 0; the store has no task yet, and add WHAT makes the first";
    check_fail(&step(&s, "person show 0"), 1, msg);
    assert!(s.0.exists());
}

// ------------------------------------------------------------- CLI-read-only

#[test]
fn cli_read_only_show_adds_no_entry() {
    let s = fresh(&["person add a"]);
    ok_on(
        &s,
        "person show 0",
        &show_of("0: a", "requested", "yes", &[]),
    );
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_read_only_next_adds_no_entry() {
    let s = fresh(&["person add a"]);
    ok_on(&s, "person next", "0 requested person: a\n");
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_read_only_help_adds_no_entry() {
    let s = ScratchStore::new();
    check_ok(&on(&s, "person", &["help"]), &help_text());
    assert_eq!(s.count(), 0);
}

#[test]
fn cli_read_only_the_help_option_adds_no_entry() {
    let s = ScratchStore::new();
    check_ok(&on(&s, "person", &["--help"]), &help_text());
    assert_eq!(s.count(), 0);
}

#[test]
fn cli_read_only_the_version_option_adds_no_entry() {
    let s = ScratchStore::new();
    check_ok(&on(&s, "person", &["--version"]), &version_line());
    assert_eq!(s.count(), 0);
}

// -------------------------------------------------------------- CLI-options

#[test]
fn cli_options_a_value_may_follow_after_an_equals_sign() {
    let c = change_of(&[], "person add --doer=haiku milk");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Person, character_doer("haiku"))
    );
}

#[test]
fn cli_options_a_value_after_the_first_equals_sign_may_hold_another() {
    let c = change_of(&[], "person add --doer=a=b milk");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Person, character_doer("a=b"))
    );
}

#[test]
fn cli_options_a_value_may_look_like_an_option() {
    let c = change_of(&[], "person add milk --doer --help");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Person, character_doer("--help"))
    );
}

#[test]
fn cli_options_a_value_may_be_the_end_mark() {
    let c = change_of(&[], "person add milk --doer --");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Person, character_doer("--"))
    );
}

#[test]
fn cli_options_come_before_the_subcommand() {
    let c = change_of(&[], "person --doer haiku --when check add milk");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Check, character_doer("haiku"))
    );
}

#[test]
fn cli_options_come_between_operands() {
    let s = fresh(&["person add a", "person add b"]);
    let args = [
        "link",
        "1",
        "--store",
        s.path(),
        "part-of",
        "--as",
        "person",
        "0",
    ];
    check_ok(&go(&args, None, None), "task 1: part-of 0\n");
}

#[test]
fn cli_options_come_after_the_operands() {
    let c = change_of(&[], "person add milk --when check --doer haiku");
    assert_eq!(
        c,
        add_change("milk", DoneWhen::Check, character_doer("haiku"))
    );
}

#[test]
fn cli_options_the_store_may_follow_an_equals_sign() {
    let s = ScratchStore::new();
    let arg = format!("--store={}", s.path());
    check_ok(
        &go(&[arg.as_str(), "--as", "person", "add", "x"], None, None),
        "task 0: requested\n",
    );
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_options_the_caller_may_follow_an_equals_sign() {
    let s = ScratchStore::new();
    let o = go(&["--store", s.path(), "--as=haiku", "add", "x"], None, None);
    check_ok(&o, "task 0: requested\n");
    assert_eq!(
        s.entries()[0].writer,
        Writer::Character("haiku".to_string())
    );
}

#[test]
fn cli_options_the_limit_may_follow_an_equals_sign() {
    let s = fresh(&["person add a", "person add b"]);
    let o = step(&s, "person next --limit=1");
    check(
        &o,
        0,
        "0 requested person: a\n",
        "thread-flow-cli: 1 more tasks are ready; --limit 2 shows them all\n",
    );
}

#[test]
fn cli_options_the_short_help_is_dash_h_alone() {
    check_fail(&go(&["-help"], None, None), 2, &unknown_option("-help"));
}

// ------------------------------------------------------- CLI-options-strict

#[test]
fn cli_options_strict_an_unknown_option() {
    bad("person next --jsn", 2, &unknown_option("--jsn"));
}

#[test]
fn cli_options_strict_a_near_option_is_not_guessed() {
    bad("person next --stor x", 2, &unknown_option("--stor"));
}

#[test]
fn cli_options_strict_a_short_option_that_is_unknown() {
    bad("person next -x", 2, &unknown_option("-x"));
}

#[test]
fn cli_options_strict_a_flag_takes_no_value() {
    bad("person next --help=x", 2, &unknown_option("--help=x"));
}

#[test]
fn cli_options_strict_an_option_given_twice() {
    bad("person next --doer a --doer b", 2, "--doer is given twice");
}

#[test]
fn cli_options_strict_an_option_given_twice_in_both_forms() {
    bad("person next --doer a --doer=b", 2, "--doer is given twice");
}

#[test]
fn cli_options_strict_the_store_option_given_twice() {
    let args = ["--store", "a", "--store", "b", "next"];
    check_fail(&go(&args, None, None), 2, "--store is given twice");
}

#[test]
fn cli_options_strict_an_option_with_no_value() {
    bad("person next --doer", 2, "--doer needs a value: --doer WHO");
}

#[test]
fn cli_options_strict_the_store_with_no_value() {
    let o = go(&["next", "--store"], None, None);
    check_fail(&o, 2, "--store needs a value: --store PATH");
}

#[test]
fn cli_options_strict_the_caller_with_no_value() {
    let o = go(&["next", "--as"], None, None);
    check_fail(&o, 2, "--as needs a value: --as WHO");
}

#[test]
fn cli_options_strict_the_mark_with_no_value() {
    bad(
        "person add x --when",
        2,
        "--when needs a value: --when WHEN",
    );
}

#[test]
fn cli_options_strict_the_limit_with_no_value() {
    bad("person next --limit", 2, "--limit needs a value: --limit N");
}

#[test]
fn cli_options_strict_an_option_the_subcommand_does_not_use() {
    bad(
        "person next --when check",
        2,
        "--when goes with add, not with next",
    );
}

// ----------------------------------------------------- CLI-end-of-options

#[test]
fn cli_end_of_options_an_argument_after_it_is_an_operand() {
    let c = change_of(&[], "person add -- --jsn");
    assert_eq!(c, add_change("--jsn", DoneWhen::Person, Doer::Person));
}

#[test]
fn cli_end_of_options_an_option_after_it_is_one_operand_too_many() {
    let msg = format!("\"--doer\" is one operand too many for add{TOO_MANY_TAIL}");
    bad("person add x -- --doer", 2, &msg);
}

#[test]
fn cli_end_of_options_a_dash_alone_is_no_option() {
    let s = ScratchStore::new();
    let o = on_in(&s, "person", &["add", "-"], b"milk");
    check_ok(&o, "task 0: requested\n");
}

// ---------------------------------------------------------------- CLI-text

#[test]
fn cli_text_of_1000_bytes_is_accepted() {
    let s = ScratchStore::new();
    let long = "a".repeat(1000);
    check_ok(&on(&s, "person", &["add", &long]), "task 0: requested\n");
    assert_eq!(first_text(&s), long);
}

#[test]
fn cli_text_of_1001_bytes_is_too_long() {
    let s = ScratchStore::new();
    let o = on(&s, "person", &["add", &"a".repeat(1001)]);
    check_fail(&o, 2, "the text is 1001 bytes, and the largest is 1000");
}

#[test]
fn cli_text_is_held_to_bytes_not_characters() {
    let s = ScratchStore::new();
    let o = on(&s, "person", &["add", &"é".repeat(501)]);
    check_fail(&o, 2, "the text is 1002 bytes, and the largest is 1000");
}

#[test]
fn cli_text_of_white_space_alone_is_accepted() {
    let s = ScratchStore::new();
    check_ok(&on(&s, "person", &["add", "  "]), "task 0: requested\n");
    assert_eq!(first_text(&s), "  ");
}

#[test]
fn cli_text_may_hold_a_line_break_and_a_tab() {
    let s = ScratchStore::new();
    check_ok(
        &on(&s, "person", &["add", "a\nb\tc"]),
        "task 0: requested\n",
    );
    assert_eq!(first_text(&s), "a\nb\tc");
}

#[test]
fn cli_text_is_one_operand_for_a_counter() {
    let s = fresh(&["person add a"]);
    let o = on(&s, "person", &["counter", "0", "two words"]);
    check_ok(&o, "task 0: countered\n");
}

#[test]
fn cli_text_checks_empty_before_the_rest() {
    bad("person add ''", 2, "the text is empty");
}

#[test]
fn cli_text_checks_too_long_before_a_control_character() {
    let s = ScratchStore::new();
    let mixed = format!("\u{1}{}", "a".repeat(1203));
    let o = on(&s, "person", &["add", &mixed]);
    check_fail(&o, 2, "the text is 1204 bytes, and the largest is 1000");
}

#[test]
fn cli_text_refuses_a_control_character() {
    let s = ScratchStore::new();
    let o = on(&s, "person", &["add", "a\u{1b}b"]);
    check_fail(&o, 2, "the text holds a control character");
}

#[test]
fn cli_text_refuses_a_carriage_return_in_an_argument() {
    let s = ScratchStore::new();
    let o = on(&s, "person", &["add", "a\rb"]);
    check_fail(&o, 2, "the text holds a control character");
}

#[test]
fn cli_text_refuses_an_argument_that_is_not_utf8() {
    let mut all = os(&["--store", "x", "--as", "person", "add"]);
    all.push(not_utf8());
    check_fail(&exec(&all, None, None, b""), 2, "an argument is not UTF-8");
}

#[test]
fn cli_text_of_a_result_is_held_to_the_same_checks() {
    let s = fresh(&["person add a", "person promise 0"]);
    fails_on(&s, "person done 0 ''", 2, "the text is empty");
}

#[test]
fn cli_text_of_an_offer_is_held_to_the_same_checks() {
    let s = fresh(&["person add a"]);
    let o = on(&s, "person", &["counter", "0", "a\u{7}"]);
    check_fail(&o, 2, "the text holds a control character");
}

// ---------------------------------------------------------------- CLI-stdin

#[test]
fn cli_stdin_gives_the_text_with_one_line_break_dropped() {
    assert_eq!(stdin_text(b"hello\n"), "hello");
}

#[test]
fn cli_stdin_gives_the_text_when_it_has_no_line_break_at_the_end() {
    assert_eq!(stdin_text(b"hello"), "hello");
}

#[test]
fn cli_stdin_drops_only_one_line_break() {
    assert_eq!(stdin_text(b"hello\n\n"), "hello\n");
}

#[test]
fn cli_stdin_turns_carriage_return_and_line_break_into_one_line_break() {
    assert_eq!(stdin_text(b"a\r\nb\r\n"), "a\nb");
}

#[test]
fn cli_stdin_gives_a_text_of_a_dash_alone() {
    assert_eq!(stdin_text(b"-\n"), "-");
}

#[test]
fn cli_stdin_reads_to_its_end() {
    assert_eq!(stdin_text(b"one\ntwo\nthree\n"), "one\ntwo\nthree");
}

#[test]
fn cli_stdin_keeps_a_carriage_return_that_no_line_break_follows_as_a_control_character() {
    stdin_fails(b"a\rb", "the text holds a control character");
}

#[test]
fn cli_stdin_that_is_empty_is_an_empty_text() {
    stdin_fails(b"", "the text is empty");
}

#[test]
fn cli_stdin_of_a_line_break_alone_is_an_empty_text() {
    stdin_fails(b"\n", "the text is empty");
}

#[test]
fn cli_stdin_holds_the_text_to_the_size() {
    let mut big = vec![b'a'; 1204];
    big.push(b'\n');
    stdin_fails(&big, "the text is 1204 bytes, and the largest is 1000");
}

#[test]
fn cli_stdin_that_is_not_utf8_is_an_error() {
    stdin_fails(&[0xff, 0xfe], "standard input is not UTF-8");
}

#[test]
fn cli_stdin_gives_the_text_of_a_counter() {
    let s = fresh(&["person add a"]);
    let o = on_in(&s, "person", &["counter", "0", "-"], b"other\n");
    check_ok(&o, "task 0: countered\n");
    let want = Change::Counter {
        task: id(0),
        offer: terms("other"),
    };
    assert_eq!(s.entries()[1].change, want);
}

#[test]
fn cli_stdin_gives_the_result_of_a_report() {
    let s = fresh(&["person add a", "person promise 0"]);
    let o = on_in(&s, "person", &["done", "0", "-"], b"finished\r\n");
    check_ok(&o, "task 0: reported-done\n");
    let want = Change::ReportDone {
        task: id(0),
        result: What::new("finished").expect("a result"),
    };
    assert_eq!(s.entries()[2].change, want);
}

// ------------------------------------------------------------- CLI-no-prompt

#[test]
fn cli_no_prompt_a_run_does_not_wait_for_standard_input() {
    let s = ScratchStore::new();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_thread-flow-cli"));
    cmd.args(["--store", s.path(), "--as", "person", "add", "x"])
        .env_remove("THREAD_FLOW_STORE")
        .env_remove("THREAD_FLOW_AS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("start the program");
    let _held_open = child.stdin.take();
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().expect("poll") {
            break st;
        }
        if started.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            panic!("the run waited for standard input");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut pipe = child.stdout.take().expect("standard output");
    pipe.read_to_end(&mut out).expect("read standard output");
    let mut pipe = child.stderr.take().expect("standard error");
    pipe.read_to_end(&mut err).expect("read standard error");
    assert_eq!(text(&out), "task 0: requested\n");
    assert_eq!(text(&err), "");
    assert_eq!(status.code(), Some(0));
}

// -------------------------------------------------------------- CLI-numbers

#[test]
fn cli_numbers_with_zeros_in_front_are_accepted() {
    let s = fresh(&["person add a"]);
    ok_on(&s, "person promise 000", "task 0: promised\n");
}

#[test]
fn cli_numbers_that_are_letters_are_refused() {
    bad("person promise two", 2, &not_a_number("two"));
}

#[test]
fn cli_numbers_with_a_trailing_letter_are_refused() {
    bad("person show 3x", 2, &not_a_number("3x"));
}

#[test]
fn cli_numbers_with_a_plus_sign_are_refused() {
    bad("person show +3", 2, &not_a_number("+3"));
}

#[test]
fn cli_numbers_that_are_empty_are_refused() {
    bad("person show ''", 2, &not_a_number(""));
}

#[test]
fn cli_numbers_that_are_a_dash_alone_are_refused() {
    bad("person show -", 2, &not_a_number("-"));
}

#[test]
fn cli_numbers_over_the_largest_are_refused() {
    let msg = "\"18446744073709551616\" is over the largest task number";
    bad("person show 18446744073709551616", 2, msg);
}

#[test]
fn cli_numbers_that_are_very_large_are_refused() {
    let msg = "\"99999999999999999999\" is over the largest task number";
    bad("person promise 99999999999999999999", 2, msg);
}

#[test]
fn cli_numbers_up_to_the_largest_are_numbers() {
    let msg = "there is no task 18446744073709551615; the store has no task yet, and add WHAT makes the first";
    bad("person show 18446744073709551615", 1, msg);
}

#[test]
fn cli_numbers_in_a_link_are_checked_for_the_second_task_too() {
    bad("person link 0 part-of two", 2, &not_a_number("two"));
}

// ---------------------------------------------------------------- CLI-names

#[test]
fn cli_names_an_character_name_of_100_bytes_is_accepted() {
    let name = "n".repeat(100);
    let s = ScratchStore::new();
    let o = go(
        &["--store", s.path(), "--as", &name, "add", "x"],
        None,
        None,
    );
    check_ok(&o, "task 0: requested\n");
    assert_eq!(s.entries()[0].writer, Writer::Character(name));
}

#[test]
fn cli_names_an_character_name_of_101_bytes_is_refused() {
    let name = "n".repeat(101);
    let msg = format!("--as takes person or a name with no white space, not \"{name}\"");
    check_fail(
        &go(&["--store", "x", "--as", &name, "next"], None, None),
        2,
        &msg,
    );
}

#[test]
fn cli_names_a_caller_with_white_space_is_refused() {
    let msg = "--as takes person or a name with no white space, not \"my character\"";
    check_fail(
        &go(
            &["--store", "x", "--as", "my character", "next"],
            None,
            None,
        ),
        2,
        msg,
    );
}

#[test]
fn cli_names_a_caller_from_the_variable_is_held_to_the_same_rule() {
    let msg = "--as takes person or a name with no white space, not \"my character\"";
    check_fail(
        &go(&["--store", "x", "next"], None, Some("my character")),
        2,
        msg,
    );
}

#[test]
fn cli_names_a_doer_of_100_bytes_is_accepted() {
    let name = "n".repeat(100);
    let s = ScratchStore::new();
    let o = on(&s, "person", &["add", "x", "--doer", &name]);
    check_ok(&o, "task 0: requested\n");
}

#[test]
fn cli_names_a_doer_of_101_bytes_is_refused() {
    let name = "n".repeat(101);
    let msg = format!("--doer takes person or a name with no white space, not \"{name}\"");
    check_fail(
        &on(
            &ScratchStore::new(),
            "person",
            &["add", "x", "--doer", &name],
        ),
        2,
        &msg,
    );
}

#[test]
fn cli_names_a_doer_with_white_space_is_refused() {
    let msg = "--doer takes person or a name with no white space, not \"a b\"";
    bad("person add x --doer a~b", 2, msg);
}

// ------------------------------------------------------------------ CLI-env

#[test]
fn cli_env_the_store_option_wins_over_the_variable() {
    let (a, b) = (ScratchStore::new(), ScratchStore::new());
    let o = go(
        &["--store", a.path(), "--as", "person", "add", "x"],
        Some(b.path()),
        None,
    );
    check_ok(&o, "task 0: requested\n");
    assert_eq!(a.count(), 1);
    assert!(!b.0.exists());
}

#[test]
fn cli_env_the_caller_option_wins_over_the_variable() {
    let s = ScratchStore::new();
    let o = go(
        &["--store", s.path(), "--as", "haiku", "add", "x"],
        None,
        Some("sonnet"),
    );
    check_ok(&o, "task 0: requested\n");
    assert_eq!(
        s.entries()[0].writer,
        Writer::Character("haiku".to_string())
    );
}

#[test]
fn cli_env_the_variables_serve_without_the_options() {
    let s = ScratchStore::new();
    let o = go(&["add", "x"], Some(s.path()), Some("haiku"));
    check_ok(&o, "task 0: requested\n");
    assert_eq!(
        s.entries()[0].writer,
        Writer::Character("haiku".to_string())
    );
}

#[test]
fn cli_env_an_empty_store_option_falls_back_to_the_variable() {
    let s = ScratchStore::new();
    let o = go(
        &["--store", "", "--as", "person", "add", "x"],
        Some(s.path()),
        None,
    );
    check_ok(&o, "task 0: requested\n");
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_env_an_empty_caller_option_falls_back_to_the_variable() {
    let s = ScratchStore::new();
    let o = go(
        &["--store", s.path(), "--as", "", "add", "x"],
        None,
        Some("haiku"),
    );
    check_ok(&o, "task 0: requested\n");
    assert_eq!(
        s.entries()[0].writer,
        Writer::Character("haiku".to_string())
    );
}

#[test]
fn cli_env_an_empty_store_variable_counts_as_not_given() {
    let msg = "no store given; give --store PATH or set THREAD_FLOW_STORE";
    check_fail(&go(&["next"], Some(""), Some("person")), 2, msg);
}

#[test]
fn cli_env_an_empty_caller_variable_counts_as_not_given() {
    let s = ScratchStore::new();
    let msg = "no caller given; give --as WHO or set THREAD_FLOW_AS";
    check_fail(&go(&["--store", s.path(), "next"], None, Some("")), 2, msg);
    assert!(!s.0.exists());
}

#[test]
fn cli_env_a_store_variable_that_is_not_utf8_counts_as_not_given() {
    let bad_var = not_utf8();
    let o = exec(
        &os(&["next"]),
        Some(bad_var.as_os_str()),
        Some(OsStr::new("person")),
        b"",
    );
    check_fail(
        &o,
        2,
        "no store given; give --store PATH or set THREAD_FLOW_STORE",
    );
}

#[test]
fn cli_env_a_caller_variable_that_is_not_utf8_counts_as_not_given() {
    let bad_var = not_utf8();
    let o = exec(
        &os(&["--store", "x", "next"]),
        None,
        Some(bad_var.as_os_str()),
        b"",
    );
    check_fail(
        &o,
        2,
        "no caller given; give --as WHO or set THREAD_FLOW_AS",
    );
}

#[test]
fn cli_env_no_store_is_an_error() {
    let o = go(&["--as", "person", "next"], None, None);
    check_fail(
        &o,
        2,
        "no store given; give --store PATH or set THREAD_FLOW_STORE",
    );
}

#[test]
fn cli_env_no_caller_is_an_error() {
    let s = ScratchStore::new();
    let o = go(&["--store", s.path(), "add", "x"], None, None);
    check_fail(
        &o,
        2,
        "no caller given; give --as WHO or set THREAD_FLOW_AS",
    );
    assert!(!s.0.exists());
}

#[test]
fn cli_env_help_needs_neither_a_store_nor_a_caller() {
    check_ok(&go(&["help"], None, None), &help_text());
}

// --------------------------------------------------------------- CLI-streams

#[test]
fn cli_streams_an_error_goes_to_standard_error_alone() {
    let o = go(&["promse"], None, None);
    check_fail(&o, 2, &unknown_subcommand("promse"));
}

#[test]
fn cli_streams_a_note_goes_to_standard_error_and_the_output_to_standard_output() {
    let s = fresh(&["person add a", "person add b"]);
    let o = step(&s, "person next --limit 1");
    let note = "thread-flow-cli: 1 more tasks are ready; --limit 2 shows them all\n";
    check(&o, 0, "0 requested person: a\n", note);
}

#[test]
fn cli_streams_print_no_color() {
    let s = fresh(&["person add a"]);
    let err = format!("thread-flow-cli: {}\n", unknown_subcommand("promse"));
    let cases = [
        (
            "person show 0",
            0,
            show_of("0: a", "requested", "yes", &[]),
            "",
        ),
        ("person next", 0, "0 requested person: a\n".to_string(), ""),
        ("person help", 0, help_text(), ""),
        ("person promse", 2, String::new(), err.as_str()),
    ];
    cases.into_iter().for_each(|(line, status, out, err)| {
        let o = step(&s, line);
        check(&o, status, &out, err);
        assert!(!o.stdout.contains(&0x1b) && !o.stderr.contains(&0x1b));
    });
}

#[test]
fn cli_streams_a_run_that_works_prints_nothing_to_standard_error() {
    let o = step(&fresh(&["person add a"]), "person promise 0");
    check_ok(&o, "task 0: promised\n");
}

// ---------------------------------------------------- CLI-says-what-changed

#[test]
fn cli_says_what_changed_an_add_prints_the_number_and_state() {
    let seed = ["person add a"; 7];
    ok_on(&fresh(&seed), "person add milk", "task 7: requested\n");
}

#[test]
fn cli_says_what_changed_a_move_prints_the_new_state() {
    ok_on(
        &fresh(&["person add a"]),
        "person decline 0",
        "task 0: declined\n",
    );
}

#[test]
fn cli_says_what_changed_a_counter_prints_the_new_state() {
    let s = fresh(&["person add a", "person add b"]);
    ok_on(&s, "person counter 1 other", "task 1: countered\n");
}

#[test]
fn cli_says_what_changed_a_report_prints_the_new_state() {
    let s = fresh(&["person add a", "person promise 0"]);
    ok_on(&s, "person done 0 finished", "task 0: reported-done\n");
}

#[test]
fn cli_says_what_changed_a_link_prints_the_link() {
    let s = fresh(&["person add a", "person add b", "person add c"]);
    ok_on(&s, "person link 2 waits-on 1", "task 2: waits-on 1\n");
}

// ------------------------------------------------------------ CLI-state-names

#[test]
fn cli_state_names_are_printed_letter_for_letter() {
    let promised = ["person add a", "person promise 0"];
    let reported = ["person add a", "person promise 0", "person done 0 r"];
    let released = ["person add a", "person promise 0", "person release 0"];
    let accepted = [
        "person add a",
        "person promise 0",
        "person done 0 r",
        "person accept 0",
    ];
    let cases: [(&[&str], &str, &str, &[&str]); 8] = [
        (&["person add a"], "requested", "yes", &[]),
        (
            &["person add a", "person counter 0 o"],
            "countered",
            "yes",
            &["offer: o"],
        ),
        (&promised, "promised", "yes", &[]),
        (&reported, "reported-done", "yes", &["result: r"]),
        (&["person add a", "person decline 0"], "declined", "no", &[]),
        (
            &["person add a", "person withdraw 0"],
            "withdrawn",
            "no",
            &[],
        ),
        (&released, "released", "no", &[]),
        (&accepted, "accepted", "no", &["result: r"]),
    ];
    cases.into_iter().for_each(|(seed, state, ready, extra)| {
        let want = show_of("0: a", state, ready, extra);
        ok_on(&fresh(seed), "person show 0", &want);
    });
}

#[test]
fn cli_state_names_a_lapsed_task_is_printed_as_lapsed() {
    let s = fresh(&["person add a"]);
    s.put(Change::Lapse { task: id(0) });
    ok_on(&s, "person show 0", &show_of("0: a", "lapsed", "no", &[]));
}

// ----------------------------------------------------------- CLI-one-line-text

#[test]
fn cli_one_line_text_a_line_break_a_tab_and_a_backslash_print_escaped() {
    let s = ScratchStore::new();
    check_ok(
        &on(&s, "person", &["add", "a\nb\tc\\d"]),
        "task 0: requested\n",
    );
    ok_on(&s, "person next", "0 requested person: a\\nb\\tc\\\\d\n");
}

#[test]
fn cli_one_line_text_applies_to_the_lines_of_show() {
    let s = ScratchStore::new();
    check_ok(&on(&s, "person", &["add", "a\nb"]), "task 0: requested\n");
    check_ok(
        &on(&s, "person", &["counter", "0", "o\tp"]),
        "task 0: countered\n",
    );
    let want = lines(&[
        "task 0: a\\nb",
        "state: countered",
        "doer: person",
        "requester: person",
        "done when: person",
        "level: 0",
        "ready: yes",
        "offer: o\\tp",
    ]);
    check_ok(&on(&s, "person", &["show", "0"]), &want);
}

#[test]
fn cli_one_line_text_applies_to_a_result() {
    let s = fresh(&["person add a", "person promise 0"]);
    check_ok(
        &on(&s, "person", &["done", "0", "x\\y"]),
        "task 0: reported-done\n",
    );
    let want = show_of("0: a", "reported-done", "yes", &["result: x\\\\y"]);
    ok_on(&s, "person show 0", &want);
}

#[test]
fn cli_one_line_text_applies_to_a_quoted_argument_of_an_error() {
    let msg = "\"a\\nb\" is not a task number; a task number is digits only, such as 3";
    let s = ScratchStore::new();
    check_fail(&on(&s, "person", &["promise", "a\nb"]), 2, msg);
}

// --------------------------------------------------------- CLI-error-message

#[test]
fn cli_error_message_escapes_a_double_quote_and_a_backslash() {
    let msg = "\"a\\\"b\\\\c\" is not a task number; a task number is digits only, such as 3";
    let s = ScratchStore::new();
    check_fail(&on(&s, "person", &["promise", "a\"b\\c"]), 2, msg);
}

#[test]
fn cli_error_message_prints_no_control_character_as_itself() {
    let s = ScratchStore::new();
    let o = on(&s, "person", &["promise", "a\u{1b}b"]);
    check_fail(&o, 2, &not_a_number("a\\u{1b}b"));
}

#[test]
fn cli_error_message_names_the_task_and_its_state() {
    let msg = format!("task 0 is requested, so accept does not apply; {FROM_REQUESTED}");
    bad_after(&["person add a"], "person accept 0", 1, &msg);
}

// -------------------------------------------------------- CLI-exit-status

#[test]
fn cli_exit_status_0_when_the_run_did_what_was_asked() {
    let s = fresh(&["person add a"]);
    ok_on(&s, "person next", "0 requested person: a\n");
}

#[test]
fn cli_exit_status_1_when_the_rules_refuse_the_change() {
    bad_after(&["person add a"], "person promise 3", 1, &no_task(3, 0));
}

#[test]
fn cli_exit_status_2_when_the_command_line_cannot_be_read() {
    let o = go(&["promse"], None, None);
    check_fail(&o, 2, &unknown_subcommand("promse"));
}

/// A store path that is a folder does not open.
fn folder_as_store() {
    let dir = std::env::temp_dir();
    let dir = dir.to_str().expect("a path in text");
    let o = go(&["--store", dir, "--as", "person", "next"], None, None);
    let before = format!("the store at {dir} did not open: ");
    check_reason(&o, 3, &before, "; tell the person");
}

#[test]
fn cli_exit_status_3_when_the_store_fails() {
    folder_as_store();
}

// --------------------------------------------------------- CLI-error-wording

#[test]
fn cli_error_wording_an_unknown_option() {
    bad("person next --jsn", 2, &unknown_option("--jsn"));
}

#[test]
fn cli_error_wording_an_option_given_twice() {
    bad(
        "person add x --when check --when person",
        2,
        "--when is given twice",
    );
}

#[test]
fn cli_error_wording_an_option_with_no_value() {
    bad("person next --doer", 2, "--doer needs a value: --doer WHO");
}

#[test]
fn cli_error_wording_no_subcommand() {
    check_fail(
        &go(&[], None, None),
        2,
        "no subcommand given; run thread-flow-cli --help",
    );
}

#[test]
fn cli_error_wording_an_unknown_subcommand() {
    bad("person promse 0", 2, &unknown_subcommand("promse"));
}

#[test]
fn cli_error_wording_an_option_the_subcommand_does_not_use() {
    bad(
        "person next --when check",
        2,
        "--when goes with add, not with next",
    );
}

#[test]
fn cli_error_wording_a_missing_operand() {
    bad(
        "person promise",
        2,
        "promise needs a task number: promise N",
    );
}

#[test]
fn cli_error_wording_an_operand_too_many() {
    let msg = format!("\"the\" is one operand too many for add{TOO_MANY_TAIL}");
    bad("person add buy the milk", 2, &msg);
}

#[test]
fn cli_error_wording_a_number_that_is_not_digits() {
    bad("person promise two", 2, &not_a_number("two"));
}

#[test]
fn cli_error_wording_a_number_that_is_too_large() {
    let msg = "\"99999999999999999999\" is over the largest task number";
    bad("person promise 99999999999999999999", 2, msg);
}

#[test]
fn cli_error_wording_an_empty_text() {
    bad("person add ''", 2, "the text is empty");
}

#[test]
fn cli_error_wording_a_text_that_is_too_long() {
    let o = on(&ScratchStore::new(), "person", &["add", &"a".repeat(1204)]);
    check_fail(&o, 2, "the text is 1204 bytes, and the largest is 1000");
}

#[test]
fn cli_error_wording_a_control_character_in_a_text() {
    let o = on(&ScratchStore::new(), "person", &["add", "a\u{7}b"]);
    check_fail(&o, 2, "the text holds a control character");
}

#[test]
fn cli_error_wording_an_argument_that_is_not_utf8() {
    let o = exec(&[OsString::from("next"), not_utf8()], None, None, b"");
    check_fail(&o, 2, "an argument is not UTF-8");
}

#[test]
fn cli_error_wording_a_bad_when() {
    bad(
        "person add x --when soon",
        2,
        "--when takes check, larger-task or person, not \"soon\"",
    );
}

#[test]
fn cli_error_wording_a_bad_limit() {
    bad(
        "person next --limit 0",
        2,
        "--limit takes a number from 1 to 1000, not \"0\"",
    );
}

#[test]
fn cli_error_wording_a_limit_over_1000() {
    bad(
        "person next --limit 1001",
        2,
        "--limit takes a number from 1 to 1000, not \"1001\"",
    );
}

#[test]
fn cli_error_wording_a_limit_that_is_not_digits() {
    bad(
        "person next --limit -1",
        2,
        "--limit takes a number from 1 to 1000, not \"-1\"",
    );
}

#[test]
fn cli_error_wording_a_bad_doer() {
    bad(
        "person add x --doer ''",
        2,
        "--doer takes person or a name with no white space, not \"\"",
    );
}

#[test]
fn cli_error_wording_a_bad_doer_for_next() {
    bad(
        "person next --doer a~b",
        2,
        "--doer takes person or a name with no white space, not \"a b\"",
    );
}

#[test]
fn cli_error_wording_a_bad_kind_of_link() {
    bad(
        "person link 1 blocks 2",
        2,
        "the kind of link is part-of or waits-on, not \"blocks\"",
    );
}

#[test]
fn cli_error_wording_no_store() {
    let o = go(&["--as", "person", "next"], None, None);
    check_fail(
        &o,
        2,
        "no store given; give --store PATH or set THREAD_FLOW_STORE",
    );
}

#[test]
fn cli_error_wording_no_caller() {
    let o = go(&["--store", "x", "next"], None, None);
    check_fail(
        &o,
        2,
        "no caller given; give --as WHO or set THREAD_FLOW_AS",
    );
}

#[test]
fn cli_error_wording_a_bad_name_for_the_caller() {
    let msg = "--as takes person or a name with no white space, not \"my character\"";
    check_fail(
        &go(
            &["--store", "x", "--as", "my character", "next"],
            None,
            None,
        ),
        2,
        msg,
    );
}

#[test]
fn cli_error_wording_standard_input_that_is_not_utf8() {
    stdin_fails(&[0xc3, 0x28], "standard input is not UTF-8");
}

#[test]
fn cli_error_wording_a_store_that_does_not_open() {
    folder_as_store();
}

#[test]
fn cli_error_wording_a_store_in_a_folder_that_does_not_exist() {
    let missing = std::env::temp_dir()
        .join("gt_no_such_folder_main")
        .join("s.db");
    let path = missing.to_str().expect("a path in text");
    let o = go(&["--store", path, "--as", "person", "add", "x"], None, None);
    let before = format!("the store at {path} did not open: ");
    check_reason(&o, 3, &before, "; tell the person");
}

#[test]
fn cli_error_wording_entries_that_do_not_build_a_graph() {
    let s = ScratchStore::new();
    s.put(move_change(0, Party::Performer, Move::Promise));
    let msg = format!("entry 0 of the store does not apply: there is no task 0{BROKEN_TAIL}");
    fails_on(&s, "person next", 3, &msg);
}

#[test]
fn cli_error_wording_entries_that_do_not_build_a_graph_count_from_0() {
    let s = fresh(&["person add a", "person promise 0"]);
    s.put(move_change(0, Party::Performer, Move::Promise));
    let msg = format!(
        "entry 2 of the store does not apply: task 0 is promised, so promise does not apply{BROKEN_TAIL}"
    );
    fails_on(&s, "person show 0", 3, &msg);
}

#[test]
fn cli_error_wording_entries_that_do_not_build_a_graph_stop_a_write_too() {
    let s = fresh(&["person add a"]);
    s.put(Change::Link {
        from: id(0),
        kind: Edge::WaitsOn,
        to: id(0),
    });
    let msg =
        format!("entry 1 of the store does not apply: task 0 cannot wait on itself{BROKEN_TAIL}");
    fails_on(&s, "person promise 0", 3, &msg);
}

#[test]
fn cli_error_wording_no_such_task() {
    let seed = ["person add a"; 9];
    bad_after(&seed, "person promise 9", 1, &no_task(9, 8));
}

#[test]
fn cli_error_wording_no_such_task_with_one_task() {
    bad_after(&["person add a"], "person show 5", 1, &no_task(5, 0));
}

#[test]
fn cli_error_wording_no_such_task_in_a_store_with_none() {
    let msg = "there is no task 9; the store has no task yet, and add WHAT makes the first";
    bad("person promise 9", 1, msg);
}

#[test]
fn cli_error_wording_a_link_names_the_task_it_runs_from_first() {
    bad_after(
        &["person add a"],
        "person link 4 waits-on 5",
        1,
        &no_task(4, 0),
    );
}

#[test]
fn cli_error_wording_a_link_to_a_task_that_does_not_exist() {
    bad_after(
        &["person add a"],
        "person link 0 part-of 5",
        1,
        &no_task(5, 0),
    );
}

#[test]
fn cli_error_wording_a_doers_move_from_another_caller() {
    let msg = "task 1 is haiku's to promise, and this run is as person; next --doer person lists the tasks that are yours";
    bad_after(
        &["person add a", "person add --doer haiku b"],
        "person promise 1",
        1,
        msg,
    );
}

#[test]
fn cli_error_wording_a_move_that_does_not_apply() {
    let msg = format!("task 0 is promised, so promise does not apply; {FROM_PROMISED}");
    bad_after(
        &["person add a", "person promise 0"],
        "person promise 0",
        1,
        &msg,
    );
}

#[test]
fn cli_error_wording_a_move_on_a_task_that_has_ended() {
    let msg = "task 0 is accepted, and no move applies to a task that has ended";
    let seed = [
        "person add a",
        "person promise 0",
        "person done 0 r",
        "person accept 0",
    ];
    bad_after(&seed, "person promise 0", 1, msg);
}

#[test]
fn cli_error_wording_a_link_from_a_task_to_itself_that_waits() {
    bad_after(
        &["person add a"; 3],
        "person link 2 waits-on 2",
        1,
        "task 2 cannot wait on itself",
    );
}

#[test]
fn cli_error_wording_a_link_from_a_task_to_itself_that_is_a_part() {
    bad_after(
        &["person add a"; 3],
        "person link 2 part-of 2",
        1,
        "task 2 cannot be part of itself",
    );
}

#[test]
fn cli_error_wording_a_link_the_graph_already_has() {
    let seed = [
        "person add a",
        "person add b",
        "person add c",
        "person link 2 waits-on 1",
    ];
    bad_after(
        &seed,
        "person link 2 waits-on 1",
        1,
        "task 2 already waits-on task 1",
    );
}

#[test]
fn cli_error_wording_a_second_larger_task() {
    let seed = [
        "person add a",
        "person add b",
        "person add c",
        "person link 2 part-of 0",
    ];
    let msg = "task 2 is already part of task 0, and a task is part of one larger task";
    bad_after(&seed, "person link 2 part-of 1", 1, msg);
}

#[test]
fn cli_error_wording_a_link_that_would_close_a_cycle() {
    let seed = [
        "person add a",
        "person add b",
        "person add c",
        "person link 2 waits-on 1",
    ];
    bad_after(
        &seed,
        "person link 1 waits-on 2",
        1,
        "task 1 waits-on 2 would close a cycle",
    );
}

// -------------------------------------------------------- CLI-error-variants

#[test]
fn cli_error_variants_an_option_that_does_not_go_with_promise() {
    bad(
        "person promise 0 --doer x",
        2,
        "--doer goes with add and next, not with promise",
    );
}

#[test]
fn cli_error_variants_a_limit_that_does_not_go_with_add() {
    bad(
        "person add x --limit 3",
        2,
        "--limit goes with next, not with add",
    );
}

#[test]
fn cli_error_variants_a_mark_that_does_not_go_with_show() {
    bad(
        "person show 0 --when check",
        2,
        "--when goes with add, not with show",
    );
}

#[test]
fn cli_error_variants_a_missing_operand_of_add() {
    bad("person add", 2, "add needs a text: add WHAT");
}

#[test]
fn cli_error_variants_a_missing_first_operand_of_link() {
    bad(
        "person link",
        2,
        "link needs a task number: link N part-of M",
    );
}

#[test]
fn cli_error_variants_a_missing_kind_of_link() {
    bad(
        "person link 1",
        2,
        "link needs a kind of link: link N part-of M",
    );
}

#[test]
fn cli_error_variants_a_missing_second_task_of_link() {
    bad(
        "person link 1 waits-on",
        2,
        "link needs a second task number: link N part-of M",
    );
}

#[test]
fn cli_error_variants_a_missing_operand_of_each_single_task_subcommand() {
    [
        "promise", "decline", "release", "withdraw", "accept", "reject", "show",
    ]
    .into_iter()
    .for_each(|name| {
        let msg = format!("{name} needs a task number: {name} N");
        bad(&format!("person {name}"), 2, &msg);
    });
}

#[test]
fn cli_error_variants_a_missing_task_of_counter() {
    bad(
        "person counter",
        2,
        "counter needs a task number: counter N WHAT",
    );
}

#[test]
fn cli_error_variants_a_missing_text_of_counter() {
    bad(
        "person counter 0",
        2,
        "counter needs a text: counter N WHAT",
    );
}

#[test]
fn cli_error_variants_a_missing_task_of_done() {
    bad("person done", 2, "done needs a task number: done N RESULT");
}

#[test]
fn cli_error_variants_a_missing_result_of_done() {
    bad("person done 0", 2, "done needs a result: done N RESULT");
}

#[test]
fn cli_error_variants_a_link_the_graph_already_has_of_part_of() {
    let seed = ["person add a", "person add b", "person link 1 part-of 0"];
    bad_after(
        &seed,
        "person link 1 part-of 0",
        1,
        "task 1 already part-of task 0",
    );
}

#[test]
fn cli_error_variants_a_link_that_would_close_a_cycle_of_part_of() {
    let seed = [
        "person add a",
        "person add b",
        "person add c",
        "person link 2 part-of 1",
    ];
    bad_after(
        &seed,
        "person link 1 part-of 2",
        1,
        "task 1 part-of 2 would close a cycle",
    );
}

#[test]
fn cli_error_variants_a_cycle_that_mixes_both_kinds() {
    let seed = ["person add a", "person add b", "person link 1 waits-on 0"];
    bad_after(
        &seed,
        "person link 0 part-of 1",
        1,
        "task 0 part-of 1 would close a cycle",
    );
}

#[test]
fn cli_error_variants_a_stored_plain_move_that_is_a_counter() {
    let s = fresh(&["person add a"; 4]);
    s.put(move_change(3, Party::Performer, Move::Counter));
    let msg = format!(
        "entry 4 of the store does not apply: task 3 cannot take a counter as a plain move{BROKEN_TAIL}"
    );
    fails_on(&s, "person next", 3, &msg);
}

#[test]
fn cli_error_variants_a_stored_hand_over_that_is_not_allowed() {
    let s = fresh(&["person add a", "person promise 0"]);
    s.put(Change::GiveTo {
        task: id(0),
        doer: character_doer("haiku"),
    });
    let msg = format!(
        "entry 2 of the store does not apply: task 0 is promised, so hand over does not apply{BROKEN_TAIL}"
    );
    fails_on(&s, "person next", 3, &msg);
}

// ----------------------------------------------------------- CLI-moves-named

#[test]
fn cli_moves_named_from_requested() {
    let msg = format!("task 0 is requested, so accept does not apply; {FROM_REQUESTED}");
    bad_after(&["person add a"], "person accept 0", 1, &msg);
}

#[test]
fn cli_moves_named_from_countered() {
    let msg = format!("task 0 is countered, so promise does not apply; {FROM_COUNTERED}");
    bad_after(
        &["person add a", "person counter 0 o"],
        "person promise 0",
        1,
        &msg,
    );
}

#[test]
fn cli_moves_named_from_promised() {
    let msg = format!("task 0 is promised, so counter does not apply; {FROM_PROMISED}");
    bad_after(
        &["person add a", "person promise 0"],
        "person counter 0 o",
        1,
        &msg,
    );
}

#[test]
fn cli_moves_named_from_reported_done() {
    let msg = format!("task 0 is reported-done, so release does not apply; {FROM_REPORTED}");
    let seed = ["person add a", "person promise 0", "person done 0 r"];
    bad_after(&seed, "person release 0", 1, &msg);
}

#[test]
fn cli_moves_named_a_report_is_named_done() {
    let msg = format!("task 0 is requested, so done does not apply; {FROM_REQUESTED}");
    bad_after(&["person add a"], "person done 0 r", 1, &msg);
}

#[test]
fn cli_moves_named_a_withdraw_from_reported_done() {
    let msg = format!("task 0 is reported-done, so withdraw does not apply; {FROM_REPORTED}");
    let seed = ["person add a", "person promise 0", "person done 0 r"];
    bad_after(&seed, "person withdraw 0", 1, &msg);
}

#[test]
fn cli_moves_named_a_move_on_a_declined_task_has_ended() {
    let msg = "task 0 is declined, and no move applies to a task that has ended";
    bad_after(
        &["person add a", "person decline 0"],
        "person promise 0",
        1,
        msg,
    );
}

#[test]
fn cli_moves_named_a_move_on_a_withdrawn_task_has_ended() {
    let msg = "task 0 is withdrawn, and no move applies to a task that has ended";
    bad_after(
        &["person add a", "person withdraw 0"],
        "person accept 0",
        1,
        msg,
    );
}

#[test]
fn cli_moves_named_a_move_on_a_released_task_has_ended() {
    let msg = "task 0 is released, and no move applies to a task that has ended";
    let seed = ["person add a", "person promise 0", "person release 0"];
    bad_after(&seed, "person done 0 r", 1, msg);
}

// ------------------------------------------------------------------ CLI-who

#[test]
fn cli_who_refuses_a_promise_from_another_caller() {
    let msg = "task 0 is haiku's to promise, and this run is as person; next --doer person lists the tasks that are yours";
    bad_after(&["person add --doer haiku a"], "person promise 0", 1, msg);
}

#[test]
fn cli_who_refuses_a_decline_from_another_caller() {
    let msg = "task 0 is haiku's to decline, and this run is as sonnet; next --doer sonnet lists the tasks that are yours";
    bad_after(&["person add --doer haiku a"], "sonnet decline 0", 1, msg);
}

#[test]
fn cli_who_refuses_a_counter_from_another_caller() {
    let msg = "task 0 is haiku's to counter, and this run is as person; next --doer person lists the tasks that are yours";
    bad_after(&["person add --doer haiku a"], "person counter 0 o", 1, msg);
}

#[test]
fn cli_who_refuses_a_report_from_another_caller() {
    let msg = "task 0 is haiku's to done, and this run is as person; next --doer person lists the tasks that are yours";
    let seed = ["person add --doer haiku a", "haiku promise 0"];
    bad_after(&seed, "person done 0 r", 1, msg);
}

#[test]
fn cli_who_refuses_a_release_from_another_caller() {
    let msg = "task 0 is haiku's to release, and this run is as person; next --doer person lists the tasks that are yours";
    let seed = ["person add --doer haiku a", "haiku promise 0"];
    bad_after(&seed, "person release 0", 1, msg);
}

#[test]
fn cli_who_refuses_an_character_for_a_task_of_the_person() {
    let msg = "task 0 is person's to promise, and this run is as haiku; next --doer haiku lists the tasks that are yours";
    bad_after(&["person add a"], "haiku promise 0", 1, msg);
}

#[test]
fn cli_who_matches_names_byte_for_byte() {
    let msg = "task 0 is Haiku's to promise, and this run is as haiku; next --doer haiku lists the tasks that are yours";
    bad_after(&["person add --doer Haiku a"], "haiku promise 0", 1, msg);
}

#[test]
fn cli_who_lets_the_doer_move() {
    let s = fresh(&["person add --doer haiku a"]);
    ok_on(&s, "haiku promise 0", "task 0: promised\n");
}

#[test]
fn cli_who_lets_the_person_move_a_task_of_the_person() {
    ok_on(
        &fresh(&["haiku add a"]),
        "person promise 0",
        "task 0: promised\n",
    );
}

#[test]
fn cli_who_lets_any_caller_withdraw() {
    ok_on(
        &fresh(&["person add a"]),
        "sonnet withdraw 0",
        "task 0: withdrawn\n",
    );
}

#[test]
fn cli_who_lets_any_caller_accept() {
    let seed = ["person add a", "person promise 0", "person done 0 r"];
    ok_on(&fresh(&seed), "sonnet accept 0", "task 0: accepted\n");
}

#[test]
fn cli_who_lets_any_caller_reject() {
    let seed = [
        "person add --doer haiku a",
        "haiku promise 0",
        "haiku done 0 r",
    ];
    ok_on(&fresh(&seed), "sonnet reject 0", "task 0: promised\n");
}

#[test]
fn cli_who_lets_any_caller_link() {
    let s = fresh(&["person add a", "person add b"]);
    ok_on(&s, "sonnet link 1 waits-on 0", "task 1: waits-on 0\n");
}

// ----------------------------------------------------------------- CLI-show

fn spec_example() -> ScratchStore {
    fresh(&[
        "person add write~the~screen",
        "person add --doer haiku pick~the~colours",
        "person add --doer sonnet draw~the~list",
        "person add three",
        "person add four",
        "person add --doer sonnet draw~one~row",
        "person link 2 part-of 0",
        "person link 2 waits-on 1",
        "person link 5 part-of 2",
        "haiku promise 1",
        "haiku done 1 green~on~white",
        "person accept 1",
        "sonnet promise 2",
        "sonnet done 2 the~list~draws",
    ])
}

#[test]
fn cli_show_prints_the_example_of_the_spec() {
    let want = lines(&[
        "task 2: draw the list",
        "state: reported-done",
        "doer: sonnet",
        "requester: person",
        "done when: person",
        "level: 1",
        "ready: yes",
        "result: the list draws",
        "part of 0: write the screen",
        "waits on 1, accepted, result: green on white",
        "has part 5, requested, what: draw one row",
    ]);
    ok_on(&spec_example(), "person show 2", &want);
}

#[test]
fn cli_show_prints_the_first_seven_lines_of_a_new_task() {
    let want = lines(&[
        "task 0: milk",
        "state: requested",
        "doer: person",
        "requester: person",
        "done when: person",
        "level: 0",
        "ready: yes",
    ]);
    ok_on(&fresh(&["person add milk"]), "person show 0", &want);
}

#[test]
fn cli_show_prints_the_doer_the_requester_and_the_mark() {
    let seed = ["haiku add --doer sonnet --when check milk"];
    let want = lines(&[
        "task 0: milk",
        "state: requested",
        "doer: sonnet",
        "requester: haiku",
        "done when: check",
        "level: 0",
        "ready: yes",
    ]);
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_prints_the_mark_larger_task() {
    let want = lines(&[
        "task 0: a",
        "state: requested",
        "doer: person",
        "requester: person",
        "done when: larger-task",
        "level: 0",
        "ready: yes",
    ]);
    ok_on(
        &fresh(&["person add --when larger-task a"]),
        "person show 0",
        &want,
    );
}

#[test]
fn cli_show_prints_the_offer_while_the_task_is_countered() {
    let want = lines(&[
        "task 0: a",
        "state: countered",
        "doer: person",
        "requester: person",
        "done when: person",
        "level: 0",
        "ready: yes",
        "offer: other terms",
    ]);
    let seed = ["person add a", "person counter 0 other~terms"];
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_leaves_the_offer_out_once_it_is_accepted() {
    let seed = ["person add a", "person counter 0 other", "person accept 0"];
    let want = show_of("0: other", "promised", "yes", &[]);
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_keeps_the_result_through_a_reject() {
    let seed = [
        "person add a",
        "person promise 0",
        "person done 0 r",
        "person reject 0",
    ];
    let want = lines(&[
        "task 0: a",
        "state: promised",
        "doer: person",
        "requester: person",
        "done when: person",
        "level: 0",
        "ready: yes",
        "result: r",
    ]);
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_prints_each_larger_task_the_nearest_first() {
    let seed = [
        "person add top",
        "person add middle",
        "person add bottom",
        "person link 2 part-of 1",
        "person link 1 part-of 0",
    ];
    let want = lines(&[
        "task 2: bottom",
        "state: requested",
        "doer: person",
        "requester: person",
        "done when: person",
        "level: 2",
        "ready: yes",
        "part of 1: middle",
        "part of 0: top",
    ]);
    ok_on(&fresh(&seed), "person show 2", &want);
}

#[test]
fn cli_show_prints_a_task_waited_on_with_what_when_it_has_no_result() {
    let seed = ["person add a", "person add b", "person link 0 waits-on 1"];
    let want = lines(&[
        "task 0: a",
        "state: requested",
        "doer: person",
        "requester: person",
        "done when: person",
        "level: 0",
        "ready: no",
        "waits on 1, requested, what: b",
    ]);
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_prints_the_waits_on_lines_in_the_order_linked() {
    let seed = [
        "person add a",
        "person add b",
        "person add c",
        "person link 0 waits-on 2",
        "person link 0 waits-on 1",
    ];
    let extra = [
        "waits on 2, requested, what: c",
        "waits on 1, requested, what: b",
    ];
    let want = show_of("0: a", "requested", "no", &extra);
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_prints_the_has_part_lines_in_the_order_linked() {
    let seed = [
        "person add a",
        "person add b",
        "person add c",
        "person link 2 part-of 0",
        "person link 1 part-of 0",
    ];
    let extra = [
        "has part 2, requested, what: c",
        "has part 1, requested, what: b",
    ];
    let want = show_of("0: a", "requested", "yes", &extra);
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_prints_a_part_with_its_result_when_it_has_one() {
    let seed = [
        "person add a",
        "person add b",
        "person link 1 part-of 0",
        "person promise 1",
        "person done 1 fin",
    ];
    let extra = ["has part 1, reported-done, result: fin"];
    let want = show_of("0: a", "requested", "yes", &extra);
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_says_ready_no_for_a_task_that_has_ended() {
    let want = show_of("0: a", "declined", "no", &[]);
    ok_on(
        &fresh(&["person add a", "person decline 0"]),
        "person show 0",
        &want,
    );
}

#[test]
fn cli_show_says_ready_yes_once_the_task_waited_on_is_accepted() {
    let seed = [
        "person add a",
        "person add b",
        "person link 0 waits-on 1",
        "person promise 1",
        "person done 1 r",
        "person accept 1",
    ];
    let want = show_of(
        "0: a",
        "requested",
        "yes",
        &["waits on 1, accepted, result: r"],
    );
    ok_on(&fresh(&seed), "person show 0", &want);
}

#[test]
fn cli_show_of_a_task_that_does_not_exist() {
    bad_after(&["person add a"], "person show 3", 1, &no_task(3, 0));
}

// ----------------------------------------------------------------- CLI-next

#[test]
fn cli_next_prints_one_line_for_each_ready_task() {
    let seed = [
        "person add --doer haiku pick~colours",
        "person add write~screen",
    ];
    let want = lines(&[
        "0 requested haiku: pick colours",
        "1 requested person: write screen",
    ]);
    ok_on(&fresh(&seed), "person next", &want);
}

#[test]
fn cli_next_prints_the_state_of_each_task() {
    let seed = ["person add --doer haiku a", "haiku promise 0"];
    ok_on(&fresh(&seed), "person next", "0 promised haiku: a\n");
}

#[test]
fn cli_next_leaves_out_a_task_that_has_ended() {
    let seed = ["person add a", "person add b", "person decline 0"];
    ok_on(&fresh(&seed), "person next", "1 requested person: b\n");
}

#[test]
fn cli_next_leaves_out_a_task_that_waits_on_a_task_not_accepted() {
    let seed = ["person add a", "person add b", "person link 0 waits-on 1"];
    ok_on(&fresh(&seed), "person next", "1 requested person: b\n");
}

#[test]
fn cli_next_takes_in_a_task_once_the_task_it_waits_on_is_accepted() {
    let seed = [
        "person add a",
        "person add b",
        "person link 0 waits-on 1",
        "person promise 1",
        "person done 1 r",
        "person accept 1",
    ];
    ok_on(&fresh(&seed), "person next", "0 requested person: a\n");
}

#[test]
fn cli_next_puts_the_task_with_more_waiting_first() {
    let seed = [
        "person add a",
        "person add b",
        "person add c",
        "person add d",
        "person add e",
        "person link 3 waits-on 1",
        "person link 3 waits-on 2",
        "person link 4 waits-on 2",
    ];
    let want = lines(&[
        "2 requested person: c",
        "1 requested person: b",
        "0 requested person: a",
    ]);
    ok_on(&fresh(&seed), "person next", &want);
}

#[test]
fn cli_next_puts_a_stored_priority_first() {
    let s = fresh(&["person add a", "person add b", "person add c"]);
    s.put(Change::OwnPriority {
        task: id(2),
        priority: Some(-1),
    });
    s.put(Change::OwnPriority {
        task: id(1),
        priority: Some(5),
    });
    // The owner's rule: zero and above first, then none, then below zero
    // (C-pass-keys, Nov 21).
    let want = lines(&[
        "1 requested person: b",
        "0 requested person: a",
        "2 requested person: c",
    ]);
    ok_on(&s, "person next", &want);
}

#[test]
fn cli_next_with_a_doer_prints_only_that_doers_tasks() {
    let seed = [
        "person add --doer haiku a",
        "person add b",
        "person add --doer haiku c",
    ];
    let want = lines(&["0 requested haiku: a", "2 requested haiku: c"]);
    ok_on(&fresh(&seed), "person next --doer haiku", &want);
}

#[test]
fn cli_next_with_the_person_as_doer() {
    let seed = ["person add --doer haiku a", "person add b"];
    ok_on(
        &fresh(&seed),
        "person next --doer person",
        "1 requested person: b\n",
    );
}

#[test]
fn cli_next_prints_20_lines_at_most() {
    let s = ScratchStore::new();
    s.fill(30);
    let o = step(&s, "person next");
    let note = "thread-flow-cli: 10 more tasks are ready; --limit 30 shows them all\n";
    check(&o, 0, &expected_lines(20), note);
}

#[test]
fn cli_next_prints_as_many_lines_as_the_limit() {
    let s = ScratchStore::new();
    s.fill(5);
    let o = step(&s, "person next --limit 3");
    let note = "thread-flow-cli: 2 more tasks are ready; --limit 5 shows them all\n";
    check(&o, 0, &expected_lines(3), note);
}

#[test]
fn cli_next_takes_a_limit_of_1000() {
    let s = ScratchStore::new();
    s.fill(3);
    ok_on(
        &s,
        "person next --limit 1000",
        &lines(&[
            "0 requested person: t0",
            "1 requested person: t1",
            "2 requested person: t2",
        ]),
    );
}

#[test]
fn cli_next_takes_a_limit_with_zeros_in_front() {
    let s = ScratchStore::new();
    s.fill(2);
    ok_on(
        &s,
        "person next --limit 002",
        &lines(&["0 requested person: t0", "1 requested person: t1"]),
    );
}

#[test]
fn cli_next_ends_with_status_0_when_no_task_is_ready() {
    let o = step(&ScratchStore::new(), "person next");
    check(&o, 0, "", "thread-flow-cli: no task is ready\n");
}

// ------------------------------------------------------------ CLI-next-notes

#[test]
fn cli_next_notes_say_that_no_task_is_ready() {
    let o = step(&fresh(&["person add a", "person decline 0"]), "person next");
    check(&o, 0, "", "thread-flow-cli: no task is ready\n");
}

#[test]
fn cli_next_notes_say_that_no_task_is_ready_for_the_doer() {
    let o = step(&fresh(&["person add a"]), "person next --doer haiku");
    check(&o, 0, "", "thread-flow-cli: no task is ready for haiku\n");
}

#[test]
fn cli_next_notes_say_that_no_task_is_ready_for_the_person() {
    let o = step(
        &fresh(&["person add --doer haiku a"]),
        "person next --doer person",
    );
    check(&o, 0, "", "thread-flow-cli: no task is ready for person\n");
}

#[test]
fn cli_next_notes_say_how_many_more_tasks_are_ready_than_the_default_limit() {
    let s = filled(25);
    let o = step(&s, "person next");
    let err = "thread-flow-cli: 5 more tasks are ready; --limit 25 shows them all\n";
    check(&o, 0, &expected_lines(20), err);
}

#[test]
fn cli_next_notes_say_how_many_more_tasks_are_ready_than_the_limit() {
    let s = ScratchStore::new();
    s.fill(5);
    let o = step(&s, "person next --limit 3");
    let err = "thread-flow-cli: 2 more tasks are ready; --limit 5 shows them all\n";
    check(&o, 0, &expected_lines(3), err);
}

#[test]
fn cli_next_notes_are_none_when_the_lines_equal_the_limit() {
    let s = ScratchStore::new();
    s.fill(3);
    let o = step(&s, "person next --limit 3");
    check(&o, 0, &expected_lines(3), "");
}

// ----------------------------------------------------------------- CLI-tasks

#[test]
fn cli_tasks_a_task_keeps_the_requester_that_added_it_through_a_hand_over() {
    let s = fresh(&["haiku add --doer sonnet x", "sonnet decline 0"]);
    s.put(Change::GiveTo {
        task: id(0),
        doer: character_doer("opus"),
    });
    let want = lines(&[
        "task 0: x",
        "state: requested",
        "doer: opus",
        "requester: haiku",
        "done when: person",
        "level: 0",
        "ready: yes",
    ]);
    ok_on(&s, "person show 0", &want);
}

#[test]
fn cli_tasks_a_stored_lapse_ends_the_task() {
    let s = fresh(&["person add a", "person add b"]);
    s.put(Change::Lapse { task: id(0) });
    ok_on(&s, "person next", "1 requested person: b\n");
}

#[test]
fn cli_tasks_a_move_on_a_lapsed_task_has_ended() {
    let s = fresh(&["person add a"]);
    s.put(Change::Lapse { task: id(0) });
    let msg = "task 0 is lapsed, and no move applies to a task that has ended";
    fails_on(&s, "person promise 0", 1, msg);
}

#[test]
fn cli_tasks_builds_the_graph_from_every_entry_of_the_store() {
    let s = fresh(&["person add a"]);
    s.put(add_change("b", DoneWhen::Person, Doer::Person));
    ok_on(&s, "person add c", "task 2: requested\n");
}

#[test]
fn cli_next_notes_count_the_tasks_of_the_doer_for_the_total() {
    let s = ScratchStore::new();
    (0..3).into_iter().for_each(|_| {
        s.put(add_change("h", DoneWhen::Person, character_doer("haiku")));
    });
    s.fill(2);
    let o = step(&s, "person next --doer haiku --limit 2");
    let err = "thread-flow-cli: 1 more tasks are ready; --limit 3 shows them all\n";
    check(&o, 0, "0 requested haiku: h\n1 requested haiku: h\n", err);
}

/// A store with `n` ready tasks of the person.
fn filled(n: usize) -> ScratchStore {
    let s = ScratchStore::new();
    s.fill(n);
    s
}

/// The lines `next` prints for the first `n` tasks that `fill` made.
fn expected_lines(n: usize) -> String {
    (0..n)
        .map(|i| format!("{i} requested person: t{i}\n"))
        .collect()
}

fn too_many(arg: &str, name: &str) -> String {
    format!("\"{arg}\" is one operand too many for {name}{TOO_MANY_TAIL}")
}

#[test]
fn cli_error_wording_an_operand_too_many_for_a_move() {
    bad("person promise 1 4", 2, &too_many("4", "promise"));
}

#[test]
fn cli_error_wording_an_operand_too_many_for_link() {
    bad("person link 0 part-of 1 2", 2, &too_many("2", "link"));
}

#[test]
fn cli_error_wording_an_operand_too_many_for_counter() {
    bad("person counter 0 x y", 2, &too_many("y", "counter"));
}

#[test]
fn cli_error_wording_an_operand_too_many_for_done() {
    bad("person done 0 r y", 2, &too_many("y", "done"));
}

#[test]
fn cli_error_wording_an_operand_too_many_for_show() {
    bad("person show 0 4", 2, &too_many("4", "show"));
}

#[test]
fn cli_error_wording_an_operand_too_many_for_next() {
    bad("person next 5", 2, &too_many("5", "next"));
}

#[test]
fn cli_error_wording_an_operand_too_many_that_is_also_bad_is_one_too_many() {
    bad("person promise 1 two", 2, &too_many("two", "promise"));
}

// ------------------------------------------- streams and stdio that fail

/// Runs `args` with the given standard input, output, and error, and no
/// variables. A stream that is not piped comes back empty.
fn run_io(args: &[&str], stdin: Stdio, out: Stdio, err: Stdio) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_thread-flow-cli"));
    cmd.args(args)
        .env_remove("THREAD_FLOW_STORE")
        .env_remove("THREAD_FLOW_AS")
        .stdin(stdin)
        .stdout(out)
        .stderr(err);
    cmd.spawn()
        .expect("start the program")
        .wait_with_output()
        .expect("wait for the program")
}

/// A file opened for reading only, as a stream that cannot be written to.
fn unwritable() -> (ScratchStore, Stdio) {
    let guard = ScratchStore::new();
    fs::write(&guard.0, b"").expect("make the file");
    let file = fs::File::open(&guard.0).expect("open for reading");
    (guard, Stdio::from(file))
}

/// A folder opened as a stream, which fails on the first read, as each
/// system opens one (`thread_flow_testkit::place::folder_as_a_stream`). A
/// file opened for writing only does not serve: Rust's standard input reads
/// a handle it may not read from as an empty stream, on purpose.
fn unreadable() -> (ScratchDir, Stdio) {
    let dir = ScratchDir::new();
    let folder = thread_flow_testkit::place::folder_as_a_stream(&dir.0).expect("open the folder");
    (dir, Stdio::from(folder))
}

fn as_person<'a>(s: &'a ScratchStore, rest: &[&'a str]) -> Vec<&'a str> {
    let mut all = vec!["--store", s.path(), "--as", "person"];
    all.extend_from_slice(rest);
    all
}

/// Runs `rest` as the person with standard output that cannot be written.
fn dead_out(s: &ScratchStore, rest: &[&str]) -> Output {
    let (_guard, out) = unwritable();
    run_io(&as_person(s, rest), Stdio::null(), out, Stdio::piped())
}

/// Runs `rest` as the person with standard error that cannot be written.
fn dead_err(s: &ScratchStore, rest: &[&str]) -> Output {
    let (_guard, err) = unwritable();
    run_io(&as_person(s, rest), Stdio::null(), Stdio::piped(), err)
}

fn assert_quiet_status(o: &Output, status: i32) {
    assert_eq!(text(&o.stderr), "", "standard error");
    assert_eq!(o.status.code(), Some(status), "exit status");
}

fn check_dead_err(o: &Output, out: &str, status: i32) {
    assert_eq!(text(&o.stdout), out, "standard output");
    assert_eq!(o.status.code(), Some(status), "exit status");
}

#[test]
fn cli_streams_help_ends_with_0_when_standard_output_cannot_be_written() {
    assert_quiet_status(&dead_out(&ScratchStore::new(), &["--help"]), 0);
}

#[test]
fn cli_streams_version_ends_with_0_when_standard_output_cannot_be_written() {
    assert_quiet_status(&dead_out(&ScratchStore::new(), &["--version"]), 0);
}

#[test]
fn cli_streams_next_ends_with_0_when_standard_output_cannot_be_written() {
    let s = fresh(&["person add a"]);
    assert_quiet_status(&dead_out(&s, &["next"]), 0);
}

#[test]
fn cli_streams_add_keeps_its_entry_when_standard_output_cannot_be_written() {
    let s = ScratchStore::new();
    assert_quiet_status(&dead_out(&s, &["add", "x"]), 0);
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_streams_an_error_keeps_its_line_when_standard_output_cannot_be_written() {
    let o = dead_out(&ScratchStore::new(), &["promse"]);
    let want = format!("thread-flow-cli: {}\n", unknown_subcommand("promse"));
    assert_eq!(text(&o.stderr), want);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn cli_streams_help_prints_when_standard_error_cannot_be_written() {
    let o = dead_err(&ScratchStore::new(), &["--help"]);
    check_dead_err(&o, &help_text(), 0);
}

#[test]
fn cli_streams_next_prints_when_standard_error_cannot_be_written() {
    let s = fresh(&["person add a"]);
    check_dead_err(&dead_err(&s, &["next"]), "0 requested person: a\n", 0);
}

#[test]
fn cli_streams_add_keeps_its_entry_when_standard_error_cannot_be_written() {
    let s = ScratchStore::new();
    check_dead_err(&dead_err(&s, &["add", "x"]), "task 0: requested\n", 0);
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_streams_an_error_of_status_2_keeps_it_when_standard_error_cannot_be_written() {
    let o = dead_err(&ScratchStore::new(), &["promse"]);
    check_dead_err(&o, "", 2);
}

#[test]
fn cli_streams_an_error_of_status_1_keeps_it_when_standard_error_cannot_be_written() {
    let s = fresh(&["person add a"]);
    check_dead_err(&dead_err(&s, &["promise", "5"]), "", 1);
}

#[test]
fn cli_streams_next_with_no_ready_task_ends_with_0_when_standard_error_cannot_be_written() {
    check_dead_err(&dead_err(&ScratchStore::new(), &["next"]), "", 0);
}

// ------------------------------------------- CLI-one-line-text, PATH

/// Runs `next` against a store path under the temporary folder that cannot
/// open, and checks that the whole of standard error is one line whose PATH
/// is the one with `shown_folder` in place of `folder`.
fn path_prints_as(folder: &str, shown_folder: &str) {
    let tmp = std::env::temp_dir();
    let tmp = tmp.to_str().expect("a path in text");
    let sep = std::path::MAIN_SEPARATOR;
    let path = format!("{tmp}{sep}{folder}{sep}y.db");
    let shown = format!("{tmp}{sep}{shown_folder}{sep}y.db");
    let o = go(&["--store", &path, "--as", "person", "next"], None, None);
    let before = format!("the store at {shown} did not open: ");
    check_reason(&o, 3, &before, "; tell the person");
    assert!(!o.stderr.contains(&0x1b));
}

#[test]
fn cli_one_line_text_a_line_break_in_a_path_prints_as_backslash_n() {
    path_prints_as("no-such-dir\nx", "no-such-dir\\nx");
}

#[test]
fn cli_one_line_text_an_escape_in_a_path_prints_as_its_code() {
    path_prints_as("no-such-dir\u{1b}x", "no-such-dir\\u{1b}x");
}

#[test]
fn cli_one_line_text_a_backslash_in_a_path_prints_as_itself() {
    path_prints_as("no-such\\dir", "no-such\\dir");
}

// ------------------------------------------- CLI-one-line-text, stored

impl ScratchStore {
    /// Appends an entry written by `writer`.
    fn put_by(&self, writer: Writer, change: Change) {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        let entry = Entry { writer, at, change };
        self.open().append(&entry).expect("append the entry");
    }

    /// A task whose text, result, doer, and requester hold control
    /// characters, reported done.
    fn put_odd_task(&self) {
        let doer = character_doer("d\ru\u{1b}");
        let add = add_change("a\rb\u{1b}c", DoneWhen::Person, doer);
        self.put_by(Writer::Character("w\u{1b}".to_string()), add);
        self.put(move_change(0, Party::Performer, Move::Promise));
        self.put(Change::ReportDone {
            task: id(0),
            result: What::new("r\r\u{1b}").expect("a result"),
        });
    }
}

#[test]
fn cli_one_line_text_a_stored_text_name_and_result_print_on_one_line_in_show() {
    let s = ScratchStore::new();
    s.put_odd_task();
    let want = lines(&[
        "task 0: a\\rb\\u{1b}c",
        "state: reported-done",
        "doer: d\\ru\\u{1b}",
        "requester: w\\u{1b}",
        "done when: person",
        "level: 0",
        "ready: yes",
        "result: r\\r\\u{1b}",
    ]);
    ok_on(&s, "person show 0", &want);
}

#[test]
fn cli_one_line_text_a_stored_text_and_name_print_on_one_line_in_next() {
    let s = ScratchStore::new();
    s.put_odd_task();
    let want = "0 reported-done d\\ru\\u{1b}: a\\rb\\u{1b}c\n";
    ok_on(&s, "person next", want);
}

#[test]
fn cli_one_line_text_a_stored_offer_prints_on_one_line() {
    let s = fresh(&["person add a"]);
    s.put(Change::Counter {
        task: id(0),
        offer: terms("o\u{7}\r"),
    });
    let want = show_of("0: a", "countered", "yes", &["offer: o\\u{7}\\r"]);
    ok_on(&s, "person show 0", &want);
}

// ----------------------------------------- CLI-error-variants, a report

#[test]
fn cli_error_variants_a_stored_plain_move_that_is_a_report() {
    let s = ScratchStore::new();
    s.put(add_change("a", DoneWhen::Person, Doer::Person));
    s.put(move_change(0, Party::Performer, Move::Promise));
    s.put(move_change(0, Party::Performer, Move::ReportDone));
    let msg = format!(
        "entry 2 of the store does not apply: task 0 cannot take a report as a plain move{BROKEN_TAIL}"
    );
    fails_on(&s, "person next", 3, &msg);
}

// --------------------------------------- CLI-error-wording, two more rows

#[test]
#[allow(clippy::permissions_set_readonly_false)]
fn cli_error_wording_a_store_that_fails_on_a_write() {
    let s = fresh(&["person add a"]);
    let mut perms = fs::metadata(&s.0).expect("the file").permissions();
    perms.set_readonly(true);
    fs::set_permissions(&s.0, perms.clone()).expect("mark read-only");
    let o = step(&s, "person add b");
    perms.set_readonly(false);
    fs::set_permissions(&s.0, perms).expect("make writable");
    check_reason(&o, 3, "the store failed: ", "; tell the person");
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_error_wording_standard_input_that_fails_on_a_read() {
    let s = ScratchStore::new();
    let (_guard, stdin) = unreadable();
    let args = as_person(&s, &["add", "-"]);
    let o = run_io(&args, stdin, Stdio::piped(), Stdio::piped());
    check_reason(&o, 2, "standard input could not be read: ", "");
    assert_eq!(s.count(), 0);
}

// ------------------------------------------------ CLI-store-made, odd paths

/// A folder that is removed, with what it holds, when this drops.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new() -> ScratchDir {
        let guard = ScratchStore::new();
        let dir = guard.0.with_extension("d");
        fs::create_dir(&dir).expect("make the folder");
        ScratchDir(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs the program as the person with `dir` as its current folder.
fn run_in(dir: &ScratchDir, store_var: Option<&str>, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_thread-flow-cli"));
    cmd.args(["--as", "person"])
        .args(args)
        .current_dir(&dir.0)
        .env_remove("THREAD_FLOW_STORE")
        .env_remove("THREAD_FLOW_AS")
        .stdin(Stdio::null());
    if let Some(v) = store_var {
        cmd.env("THREAD_FLOW_STORE", v);
    }
    cmd.output().expect("run the program")
}

/// Adds a task at the relative store path `path`. When that works, `next`
/// with the same path must show the task; otherwise the store did not open,
/// with PATH as given.
fn odd_path_holds(path: &str, via_variable: bool, no_such_file: Option<&str>) {
    let dir = ScratchDir::new();
    let (var, opt) = if via_variable {
        (Some(path), vec![])
    } else {
        (None, vec!["--store", path])
    };
    let run = |rest: &[&str]| run_in(&dir, var, &[opt.as_slice(), rest].concat());
    let o = run(&["add", "x"]);
    if kept_here(path) {
        check_ok(&o, "task 0: requested\n");
        check_ok(&run(&["next"]), "0 requested person: x\n");
        assert!(file_named_here(&dir, path), "no file named {path}");
    } else {
        let before = format!("the store at {path} did not open: ");
        check_reason(&o, 3, &before, "; tell the person");
    }
    if let Some(name) = no_such_file {
        assert!(!dir.0.join(name).exists(), "{name} was made");
    }
}

/// Whether this device keeps a file at the path `path`, relative to a
/// folder of its own: what is written there reads back. `CLI-store-made`
/// asks the cli to use the file of that name, and to refuse when it cannot,
/// so what the device keeps decides which of the two a test expects. Which
/// names a device keeps is the device's: Windows keeps `file:uri.db` and
/// `file:uri.db?mode=memory` as parts of a file named `file` (seen on
/// Windows 11), and keeps no name holding `::`.
fn kept_here(path: &str) -> bool {
    let dir = ScratchDir::new();
    let file = dir.0.join(path);
    fs::write(&file, b"kept").is_ok() && fs::read(&file).is_ok_and(|read| read == b"kept")
}

/// Whether a file at the path `path` stands in the folder `dir`.
fn file_named_here(dir: &ScratchDir, path: &str) -> bool {
    dir.0.join(path).exists()
}

#[test]
fn cli_store_made_a_memory_path_is_a_file_name() {
    odd_path_holds(":memory:", false, None);
}

#[test]
fn cli_store_made_a_file_memory_path_is_a_file_name() {
    odd_path_holds("file::memory:", false, None);
}

#[test]
fn cli_store_made_a_file_uri_path_is_a_file_name() {
    odd_path_holds("file:uri.db", false, Some("uri.db"));
}

#[test]
fn cli_store_made_a_file_uri_path_with_options_is_a_file_name() {
    odd_path_holds("file:uri.db?mode=memory", false, Some("uri.db"));
}

// ------------------------------------- CLI-streams, a reader that has gone

/// Spawns the program with every stream piped, drops the reading end of
/// standard output (or of standard error), then gives `stdin` and closes it.
/// Gives what the other stream held, and the exit status.
fn after_reader_gone(args: &[&str], out_gone: bool, stdin: &[u8]) -> (String, Option<i32>) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_thread-flow-cli"));
    cmd.args(args)
        .env_remove("THREAD_FLOW_STORE")
        .env_remove("THREAD_FLOW_AS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("start the program");
    let (gone, kept) = (child.stdout.take(), child.stderr.take());
    let (gone, kept): (Box<dyn Read>, Box<dyn Read>) = if out_gone {
        (
            Box::new(gone.expect("a pipe")),
            Box::new(kept.expect("a pipe")),
        )
    } else {
        (
            Box::new(kept.expect("a pipe")),
            Box::new(gone.expect("a pipe")),
        )
    };
    drop(gone);
    let mut pipe = child.stdin.take().expect("standard input");
    let _ = pipe.write_all(stdin);
    drop(pipe);
    let mut held = Vec::new();
    let mut kept = kept;
    kept.read_to_end(&mut held).expect("read what was kept");
    let status = child.wait().expect("wait for the program");
    (text(&held), status.code())
}

#[test]
fn cli_streams_a_write_to_a_pipe_whose_reader_has_gone_leaves_the_status_of_add() {
    let s = ScratchStore::new();
    let args = as_person(&s, &["add", "-"]);
    let (err, status) = after_reader_gone(&args, true, b"x");
    assert_eq!((err.as_str(), status), ("", Some(0)));
    assert_eq!(s.count(), 1);
}

#[test]
fn cli_streams_an_error_to_a_pipe_whose_reader_has_gone_leaves_status_2() {
    let s = ScratchStore::new();
    let args = as_person(&s, &["add", "-"]);
    let (out, status) = after_reader_gone(&args, false, &[b'a'; 1001]);
    assert_eq!((out.as_str(), status), ("", Some(2)));
    assert_eq!(s.count(), 0);
}

/// A store path that is a file of garbage, not a database.
fn garbage_store() -> ScratchStore {
    let s = ScratchStore::new();
    fs::write(
        &s.0,
        b"this file is not a database, and holds nothing of one",
    )
    .expect("write");
    s
}

#[test]
fn cli_streams_an_error_to_a_pipe_whose_reader_has_gone_leaves_status_3() {
    let s = garbage_store();
    let args = as_person(&s, &["add", "-"]);
    let (out, status) = after_reader_gone(&args, false, b"x");
    assert_eq!((out.as_str(), status), ("", Some(3)));
}

#[test]
fn cli_streams_an_error_of_status_3_keeps_it_when_standard_error_cannot_be_written() {
    let s = garbage_store();
    check_dead_err(&dead_err(&s, &["next"]), "", 3);
}

// ---------------------------------------- CLI-next-notes, over 1,000 ready

#[test]
fn cli_next_notes_say_the_largest_limit_when_over_1000_are_ready() {
    let s = ScratchStore::new();
    s.fill(1001);
    let o = step(&s, "person next --limit 1000");
    let note = "thread-flow-cli: 1 more tasks are ready; the largest --limit is 1000\n";
    check(&o, 0, &expected_lines(1000), note);
}

#[test]
fn cli_next_notes_say_the_largest_limit_with_the_default_limit() {
    let s = ScratchStore::new();
    s.fill(1001);
    let o = step(&s, "person next");
    let note = "thread-flow-cli: 981 more tasks are ready; the largest --limit is 1000\n";
    check(&o, 0, &expected_lines(20), note);
}

#[test]
fn cli_next_notes_say_how_to_show_them_all_when_1000_are_ready() {
    let s = ScratchStore::new();
    s.fill(1000);
    let o = step(&s, "person next");
    let note = "thread-flow-cli: 980 more tasks are ready; --limit 1000 shows them all\n";
    check(&o, 0, &expected_lines(20), note);
}

#[test]
fn cli_store_made_a_colon_path_is_a_file_name() {
    odd_path_holds(":x", false, None);
}

#[test]
fn cli_store_made_a_memory_path_from_the_variable_is_a_file_name() {
    odd_path_holds(":memory:", true, None);
}

#[test]
fn cli_store_made_a_file_memory_path_from_the_variable_is_a_file_name() {
    odd_path_holds("file::memory:", true, None);
}

#[test]
fn cli_store_made_a_file_uri_path_from_the_variable_is_a_file_name() {
    odd_path_holds("file:uri.db", true, Some("uri.db"));
}

#[test]
fn cli_store_made_a_file_uri_path_with_options_from_the_variable_is_a_file_name() {
    odd_path_holds("file:uri.db?mode=memory", true, Some("uri.db"));
}

#[test]
fn cli_store_made_a_colon_path_from_the_variable_is_a_file_name() {
    odd_path_holds(":x", true, None);
}

/// A store with 1,100 ready tasks of the person and 1,001 of haiku.
fn two_doers() -> ScratchStore {
    let s = ScratchStore::new();
    s.fill(1100);
    s.fill_for("h", 1001, character_doer("haiku"));
    s
}

fn haiku_lines(n: usize) -> String {
    (0..n)
        .map(|i| format!("{} requested haiku: h{i}\n", 1100 + i))
        .collect()
}

#[test]
fn cli_next_notes_say_the_largest_limit_for_a_doer_with_over_1000_ready() {
    let o = step(&two_doers(), "person next --doer haiku --limit 1000");
    let note = "thread-flow-cli: 1 more tasks are ready; the largest --limit is 1000\n";
    check(&o, 0, &haiku_lines(1000), note);
}

#[test]
fn cli_next_notes_say_the_largest_limit_for_a_doer_with_the_default_limit() {
    let o = step(&two_doers(), "person next --doer haiku");
    let note = "thread-flow-cli: 981 more tasks are ready; the largest --limit is 1000\n";
    check(&o, 0, &haiku_lines(20), note);
}

// ------------------------------------------------- CLI-usage

/// Appends an entry written by `writer` at `at`.
fn put_at(s: &ScratchStore, writer: Writer, at: SystemTime, change: Change) {
    let entry = Entry { writer, at, change };
    s.open().append(&entry).expect("append the entry");
}

/// A request to `model` priced as `priced` says, in one use entry written at
/// `at` by `writer` on task `task`.
fn use_of(model: &str, priced: Priced, task: u64) -> Change {
    Change::Use {
        task: id(task),
        run: format!("card-{task}"),
        used: ModelUse {
            model: model.to_owned(),
            served_by: None,
            tier: None,
            usage: Usage::one(priced),
        },
    }
}

/// Appends one add, and one request of `priced` on task 0 at this moment.
fn spent(priced: Priced) -> ScratchStore {
    let s = fresh(&["person add the~work"]);
    put_at(
        &s,
        writer_of("helper"),
        SystemTime::now(),
        use_of("openrouter/a/b", priced, 0),
    );
    s
}

#[test]
fn cli_usage_prints_no_card_that_made_no_request() {
    let s = fresh(&["person add the~work", "person add other~work"]);
    put_at(
        &s,
        writer_of("helper"),
        SystemTime::now(),
        use_of("openrouter/a/b", Priced::Billed(MicroUsd::new(4_000)), 1),
    );

    let seen = step(&s, "person usage");
    let out = text(&seen.stdout);
    assert_eq!(
        out.lines().filter(|line| line.starts_with("card ")).count(),
        1,
        "{out}"
    );
    assert!(out.contains("card 1:"), "{out}");
}

#[test]
fn cli_usage_prints_nothing_was_spent_when_no_request_was_recorded() {
    ok_on(
        &fresh(&["person add the~work"]),
        "person usage",
        "nothing was spent\n",
    );
}

#[test]
fn cli_usage_prints_each_key_with_today_the_week_and_this_month() {
    let s = fresh(&["person add the~work"]);
    let part = MicroUsd::new(12_345);
    put_at(
        &s,
        writer_of("helper"),
        SystemTime::now(),
        use_of("openrouter/a/b", Priced::Billed(part), 0),
    );

    let one = "openrouter today: $0.0123, this week: $0.0123, this month: $0.0123";
    ok_on(
        &s,
        "person usage",
        &format!("{one}\ncharacter helper this month: $0.0123\ncard 0: $0.0123, 1 requests\n"),
    );
}

#[test]
fn cli_usage_prints_each_characters_month() {
    let s = spent(Priced::Billed(MicroUsd::new(2_000_000)));

    ok_on(
        &s,
        "person usage",
        "openrouter today: $2.00, this week: $2.00, this month: $2.00\ncharacter helper this month: $2.00\ncard 0: $2.00, 1 requests\n",
    );
}

#[test]
fn cli_usage_prints_each_cards_cost_with_the_tasks_part_of_it() {
    let s = fresh(&[
        "person add the~gathering",
        "person add the~invitations",
        "person link 1 part-of 0",
    ]);
    let billed = Priced::Billed(MicroUsd::new(40));
    put_at(
        &s,
        writer_of("helper"),
        SystemTime::now(),
        use_of("openrouter/a/b", billed, 0),
    );
    put_at(
        &s,
        writer_of("helper"),
        SystemTime::now(),
        Change::Use {
            task: id(1),
            run: String::from("card-1"),
            used: ModelUse {
                model: String::from("openrouter/a/b"),
                served_by: None,
                tier: None,
                usage: Usage::one(Priced::Billed(MicroUsd::new(2))),
            },
        },
    );

    let seen = step(&s, "person usage");
    check_ok(
        &seen,
        "openrouter today: $0.0000, this week: $0.0000, this month: $0.0000\ncharacter helper this month: $0.0000\ncard 0: $0.0000, 2 requests\ncard 1: $0.0000, 1 requests\n",
    );
}

#[test]
fn cli_usage_marks_an_estimate_and_a_request_with_no_price() {
    let s = fresh(&["person add the~work"]);
    put_at(
        &s,
        writer_of("helper"),
        SystemTime::now(),
        use_of("openrouter/a/b", Priced::Listed(MicroUsd::new(1_500)), 0),
    );
    put_at(
        &s,
        writer_of("helper"),
        SystemTime::now(),
        use_of("openrouter/a/b", Priced::Unknown, 0),
    );

    ok_on(
        &s,
        "person usage",
        "openrouter today: about $0.0015, 1 with no price, this week: about $0.0015, 1 with no price, this month: about $0.0015, 1 with no price\ncharacter helper this month: about $0.0015, 1 with no price\ncard 0: about $0.0015, 1 with no price, 2 requests\n",
    );
}

#[test]
fn cli_usage_adds_no_entry() {
    let s = spent(Priced::Billed(MicroUsd::new(5)));
    let before = s.count();
    let seen = step(&s, "person usage");

    check_ok(&seen, &text_seen(&s));
    assert_eq!(s.count(), before);
}

/// What `usage` prints for a store whose only request billed five millionths.
fn text_seen(s: &ScratchStore) -> String {
    let seen = step(s, "person usage");
    text(&seen.stdout)
}

/// What `--version` prints: the program's name and this build's version.
fn version_line() -> String {
    format!("thread-flow-cli {}\n", env!("CARGO_PKG_VERSION"))
}
