// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Running one command against a store (`src/run.rs`): steps 8 and 9 of
//! `CLI-order`, the entry a write appends, and everything a run prints
//! about tasks: the one line of a change, `show`, `next`, their notes, and
//! each message of a failed run (`specs/02-cli.md`,
//! sections 2.1, 2.4, and 2.5).

use std::cell::RefCell;
use std::io;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use thread_flow_cli::command::Command;
use thread_flow_cli::run::{Failed, Printed, did_not_open, run};
use thread_flow_domain::commitment::{Move, Party, State, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen};
use thread_flow_persistence::{MemoryStore, Request};
use thread_flow_ports::Store;

// Builders.

fn id(n: u64) -> TaskId {
    TaskId::numbered(n)
}

fn terms(text: &str) -> Terms {
    Terms {
        what: What::new(text).expect("a short what"),
        by: None,
    }
}

fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_234_567)
}

fn character(name: &str) -> Writer {
    Writer::Character(name.to_string())
}

fn model(name: &str) -> Doer {
    Doer::Character {
        model: name.to_string(),
    }
}

fn add_as(text: &str, mark: DoneWhen, doer: Doer) -> Change {
    Change::Add {
        terms: terms(text),
        done_when: mark,
        doer,
    }
}

fn add(text: &str) -> Change {
    add_as(text, DoneWhen::Person, Doer::Person)
}

fn add_for(text: &str, name: &str) -> Change {
    add_as(text, DoneWhen::Person, model(name))
}

fn link(from: u64, kind: Edge, to: u64) -> Change {
    Change::Link {
        from: id(from),
        kind,
        to: id(to),
    }
}

fn mv(task: u64, by: Party, mv: Move) -> Change {
    Change::Make {
        task: id(task),
        by,
        mv,
    }
}

fn promise(task: u64) -> Change {
    mv(task, Party::Performer, Move::Promise)
}

fn decline(task: u64) -> Change {
    mv(task, Party::Performer, Move::Decline)
}

fn release(task: u64) -> Change {
    mv(task, Party::Performer, Move::Release)
}

fn withdraw(task: u64) -> Change {
    mv(task, Party::Requester, Move::Withdraw)
}

fn accept(task: u64) -> Change {
    mv(task, Party::Requester, Move::Accept)
}

fn reject(task: u64) -> Change {
    mv(task, Party::Requester, Move::Reject)
}

fn offer(task: u64, text: &str) -> Change {
    Change::Counter {
        task: id(task),
        offer: terms(text),
    }
}

fn report(task: u64, text: &str) -> Change {
    Change::ReportDone {
        task: id(task),
        result: What::new(text).expect("a short what"),
    }
}

fn lapse(task: u64) -> Change {
    Change::Lapse { task: id(task) }
}

fn priority(task: u64, priority: Option<i64>) -> Change {
    Change::OwnPriority {
        task: id(task),
        priority,
    }
}

fn adds(names: &[&str]) -> Vec<Change> {
    names.iter().map(|name| add(name)).collect()
}

/// The changes that bring task `task`, just added, to `state`.
fn path(task: u64, state: State) -> Vec<Change> {
    let done = report(task, "done it");
    match state {
        // A task added stands requested, and a draft is a change of its
        // own, never a move from there.
        State::Draft => panic!("no move brings an added task to a draft"),
        State::Requested => vec![],
        State::Countered => vec![offer(task, "other terms")],
        State::Promised => vec![promise(task)],
        State::ReportedDone => vec![promise(task), done],
        State::Accepted => vec![promise(task), done, accept(task)],
        State::Declined => vec![decline(task)],
        State::Withdrawn => vec![withdraw(task)],
        State::Released => vec![promise(task), release(task)],
        State::Lapsed => vec![lapse(task)],
    }
}

const ENDED: [(State, &str); 5] = [
    (State::Accepted, "accepted"),
    (State::Declined, "declined"),
    (State::Withdrawn, "withdrawn"),
    (State::Released, "released"),
    (State::Lapsed, "lapsed"),
];

const FROM_REQUESTED: &str =
    "from requested the doer may promise, decline or counter, and the requester may withdraw";
const FROM_PROMISED: &str =
    "from promised the doer may done or release, and the requester may withdraw";

// Stores.

fn seed_by(entries: Vec<(Writer, Change)>) -> MemoryStore {
    let mut store = MemoryStore::new();
    entries.into_iter().for_each(|(writer, change)| {
        let at = UNIX_EPOCH + Duration::from_secs(1);
        store
            .append(&Entry { writer, at, change })
            .expect("the memory store keeps it");
    });
    store
}

fn seed(changes: Vec<Change>) -> MemoryStore {
    seed_by(changes.into_iter().map(|c| (Writer::Person, c)).collect())
}

/// One task, "work", the person's, in `state`.
fn one_in(state: State) -> MemoryStore {
    let mut changes = vec![add("work")];
    changes.extend(path(0, state));
    seed(changes)
}

/// One task, "work", haiku's, in `state`.
fn haiku_in(state: State) -> MemoryStore {
    let mut changes = vec![add_for("work", "haiku")];
    changes.extend(path(0, state));
    seed(changes)
}

/// A store that fails where it is told to, and keeps the order of its calls.
struct Flaky {
    kept: Vec<Entry>,
    entries_fail: bool,
    append_fail: bool,
    calls: RefCell<Vec<&'static str>>,
}

impl Flaky {
    fn new(entries_fail: bool, append_fail: bool) -> Flaky {
        Flaky {
            kept: Vec::new(),
            entries_fail,
            append_fail,
            calls: RefCell::new(Vec::new()),
        }
    }
}

impl Store for Flaky {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        self.calls.get_mut().push("append");
        if self.append_fail {
            return Err(io::Error::other("disk full"));
        }
        self.kept.push(entry.clone());
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        self.calls.borrow_mut().push("entries");
        if self.entries_fail {
            return Err(io::Error::other("disk gone"));
        }
        Ok(self.kept.clone())
    }
}

// Running.

fn go(store: &mut dyn Store, caller: &Writer, command: Command) -> Result<Printed, Failed> {
    run(&command, caller, now(), store)
}

fn ok(result: Result<Printed, Failed>) -> Printed {
    result.expect("the run works")
}

/// The output of a write by the person, with no note.
fn write(store: &mut MemoryStore, change: Change) -> String {
    write_as(store, &Writer::Person, change)
}

fn write_as(store: &mut MemoryStore, caller: &Writer, change: Change) -> String {
    let printed = ok(go(store, caller, Command::Write(change)));
    assert_eq!(printed.note, None);
    printed.output
}

fn refusal(result: Result<Printed, Failed>) -> String {
    match result {
        Err(failed @ Failed::Refused(_)) => {
            assert_eq!(failed.status(), 1);
            failed.message().to_string()
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn store_failure(result: Result<Printed, Failed>) -> String {
    match result {
        Err(failed @ Failed::Store(_)) => {
            assert_eq!(failed.status(), 3);
            failed.message().to_string()
        }
        other => panic!("expected a store failure, got {other:?}"),
    }
}

/// The message of the refusal of a write by the person.
fn refused(store: &mut MemoryStore, change: Change) -> String {
    refused_as(store, &Writer::Person, change)
}

fn refused_as(store: &mut MemoryStore, caller: &Writer, change: Change) -> String {
    refusal(go(store, caller, Command::Write(change)))
}

/// The message of the store failure of `show 0` on a store whose entries are
/// `changes`.
fn bad_entry(changes: Vec<Change>) -> String {
    store_failure(go(
        &mut seed(changes),
        &Writer::Person,
        Command::Show(id(0)),
    ))
}

fn show(store: &mut MemoryStore, task: u64) -> String {
    let printed = ok(go(store, &Writer::Person, Command::Show(id(task))));
    assert_eq!(printed.note, None);
    printed.output
}

fn show_line(store: &mut MemoryStore, task: u64, index: usize) -> String {
    show(store, task)
        .lines()
        .nth(index)
        .expect("the line is there")
        .to_string()
}

fn last_line(output: &str) -> String {
    output.lines().last().expect("a line").to_string()
}

/// What `show` prints for a person's task of the person's, ready, at the top,
/// with `extra` lines after.
fn plain(task: u64, text: &str, state: &str, extra: &[&str]) -> String {
    let mut lines = vec![
        format!("task {task}: {text}"),
        format!("state: {state}"),
        "doer: person".to_string(),
        "requester: person".to_string(),
        "done when: person".to_string(),
        "level: 0".to_string(),
        "ready: yes".to_string(),
    ];
    lines.extend(extra.iter().map(ToString::to_string));
    lines.join("\n")
}

fn next_for(store: &mut MemoryStore, doer: Option<Doer>, limit: usize) -> Printed {
    ok(go(store, &Writer::Person, Command::Next { doer, limit }))
}

fn next_all(store: &mut MemoryStore) -> Printed {
    next_for(store, None, 20)
}

fn printed(output: &str, note: Option<&str>) -> Printed {
    Printed {
        output: output.to_string(),
        note: note.map(ToString::to_string),
    }
}

/// Runs a command, and gives its result with the requests it made.
fn logged(
    store: &mut MemoryStore,
    caller: &Writer,
    command: Command,
) -> (Result<Printed, Failed>, Vec<Request>) {
    let before = store.requests().len();
    let result = go(store, caller, command);
    (result, store.requests()[before..].to_vec())
}

/// The text with a backslash, a line break and a tab, and how it prints.
const RAW: &str = "a\\b\nc\td";
const ESCAPED: &str = r"a\\b\nc\td";

// Step 8: building the graph.

#[test]
fn task_when_a_run_asks_for_the_entries_exactly_once() {
    let mut store = one_in(State::Requested);
    let (_, requests) = logged(&mut store, &Writer::Person, Command::Write(add("more")));
    assert_eq!(requests[0], Request::Entries);
    assert_eq!(
        requests.iter().filter(|r| **r == Request::Entries).count(),
        1
    );
}

#[test]
fn task_replay_the_graph_is_built_from_the_entries_in_order() {
    let mut store = seed(vec![add("first"), add("second"), link(1, Edge::PartOf, 0)]);
    assert_eq!(show_line(&mut store, 1, 5), "level: 1");
    assert_eq!(show_line(&mut store, 1, 7), "part of 0: first");
}

#[test]
fn task_replay_an_entry_by_another_writer_than_the_doer_applies_when_stored() {
    let mut store = seed_by(vec![
        (Writer::Person, add("work")),
        (character("sonnet"), promise(0)),
    ]);
    assert_eq!(show_line(&mut store, 0, 1), "state: promised");
}

#[test]
fn cli_error_wording_an_entry_that_names_no_task_is_cut_at_its_first_semicolon() {
    assert_eq!(
        bad_entry(vec![promise(0)]),
        "entry 0 of the store does not apply: there is no task 0; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_the_entry_number_counts_from_zero_by_place() {
    assert_eq!(
        bad_entry(vec![add("work"), accept(0)]),
        "entry 1 of the store does not apply: task 0 is requested, so accept does not apply; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_a_stored_bad_hand_over_is_reported_by_its_place() {
    let hand_over = Change::GiveTo {
        task: id(0),
        doer: Doer::Person,
    };
    assert_eq!(
        bad_entry(vec![add("work"), promise(0), hand_over]),
        "entry 2 of the store does not apply: task 0 is promised, so hand over does not apply; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_variants_a_stored_plain_move_that_is_a_counter_is_reported_whole() {
    let plain_counter = mv(0, Party::Performer, Move::Counter);
    assert_eq!(
        bad_entry(vec![add("work"), plain_counter]),
        "entry 1 of the store does not apply: task 0 cannot take a counter as a plain move; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_a_stored_move_on_an_ended_task_is_reported_whole() {
    assert_eq!(
        bad_entry(vec![add("work"), decline(0), promise(0)]),
        "entry 2 of the store does not apply: task 0 is declined, and no move applies to a task that has ended; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_a_stored_link_to_a_missing_task_is_cut_at_its_semicolon() {
    assert_eq!(
        bad_entry(vec![add("work"), link(0, Edge::WaitsOn, 4)]),
        "entry 1 of the store does not apply: there is no task 4; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_a_stored_link_from_itself_is_reported_whole() {
    assert_eq!(
        bad_entry(vec![add("work"), link(0, Edge::PartOf, 0)]),
        "entry 1 of the store does not apply: task 0 cannot be part of itself; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_a_stored_link_twice_is_reported_whole() {
    let changes = vec![
        add("a"),
        add("b"),
        link(1, Edge::WaitsOn, 0),
        link(1, Edge::WaitsOn, 0),
    ];
    assert_eq!(
        bad_entry(changes),
        "entry 3 of the store does not apply: task 1 already waits-on task 0; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_a_stored_second_larger_task_is_reported_whole() {
    let mut changes = adds(&["a", "b", "c"]);
    changes.extend([link(2, Edge::PartOf, 0), link(2, Edge::PartOf, 1)]);
    assert_eq!(
        bad_entry(changes),
        "entry 4 of the store does not apply: task 2 is already part of task 0, and a task is part of one larger task; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_a_stored_cycle_is_reported_whole() {
    let mut changes = adds(&["a", "b"]);
    changes.extend([link(1, Edge::WaitsOn, 0), link(0, Edge::WaitsOn, 1)]);
    assert_eq!(
        bad_entry(changes),
        "entry 3 of the store does not apply: task 0 waits-on 1 would close a cycle; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_wording_the_first_entry_that_does_not_apply_is_the_one_reported() {
    let changes = vec![add("work"), accept(0), promise(7)];
    assert!(bad_entry(changes).starts_with("entry 1 of the store"));
}

#[test]
fn cli_order_a_store_that_does_not_build_stops_show_and_next_too() {
    let mut store = seed(vec![promise(0)]);
    let bad = "entry 0 of the store does not apply: there is no task 0; no run can work until someone repairs the store; tell the person";
    let shown = go(&mut store, &Writer::Person, Command::Show(id(0)));
    assert_eq!(store_failure(shown), bad);
    let next = Command::Next {
        doer: None,
        limit: 20,
    };
    assert_eq!(store_failure(go(&mut store, &Writer::Person, next)), bad);
}

#[test]
fn cli_error_adds_nothing_a_write_on_a_store_that_does_not_build_appends_nothing() {
    let mut store = seed(vec![promise(0)]);
    let (result, requests) = logged(&mut store, &Writer::Person, Command::Write(add("x")));
    assert_eq!(result.expect_err("it fails").status(), 3);
    assert_eq!(requests, [Request::Entries]);
}

#[test]
fn cli_exit_status_a_store_that_fails_on_entries_is_a_store_failure_for_every_command() {
    let message = "the store failed: disk gone; tell the person";
    let next = Command::Next {
        doer: None,
        limit: 1,
    };
    [Command::Write(add("x")), Command::Show(id(0)), next]
        .into_iter()
        .for_each(|command| {
            let mut store = Flaky::new(true, false);
            let result = go(&mut store, &Writer::Person, command);
            assert_eq!(store_failure(result), message);
            assert_eq!(*store.calls.borrow(), ["entries"]);
        });
}

#[test]
fn cli_exit_status_a_store_that_fails_on_append_is_a_store_failure_after_one_read() {
    let mut store = Flaky::new(false, true);
    let result = go(&mut store, &Writer::Person, Command::Write(add("x")));
    assert_eq!(
        store_failure(result),
        "the store failed: disk full; tell the person"
    );
    assert_eq!(*store.calls.borrow(), ["entries", "append"]);
}

#[test]
fn cli_error_adds_nothing_a_refused_change_never_calls_append() {
    let mut store = Flaky::new(false, false);
    let result = go(&mut store, &Writer::Person, Command::Write(promise(0)));
    refusal(result);
    assert_eq!(*store.calls.borrow(), ["entries"]);
}

#[test]
fn cli_exit_status_did_not_open_is_a_store_failure_with_the_path_and_the_reason() {
    let why = io::Error::new(io::ErrorKind::NotFound, "no such file");
    let failed = did_not_open("/tmp/x.db", &why);
    assert_eq!(failed.status(), 3);
    assert_eq!(
        failed.message(),
        "the store at /tmp/x.db did not open: no such file; tell the person"
    );
    assert!(matches!(failed, Failed::Store(_)));
}

#[test]
fn cli_exit_status_a_refusal_is_status_1_and_a_store_failure_is_status_3() {
    let refused = Failed::Refused("no".to_string());
    assert_eq!((refused.status(), refused.message()), (1, "no"));
    let stored = Failed::Store("bad".to_string());
    assert_eq!((stored.status(), stored.message()), (3, "bad"));
}

// Step 9: the order of the checks.

#[test]
fn cli_order_a_missing_task_is_refused_before_the_caller_is_checked() {
    let mut store = haiku_in(State::Requested);
    assert_eq!(
        refused(&mut store, promise(5)),
        "there is no task 5; the tasks are 0 to 0"
    );
}

#[test]
fn cli_order_the_caller_is_checked_before_the_move_is_applied() {
    let mut store = haiku_in(State::Promised);
    assert_eq!(
        refused(&mut store, promise(0)),
        "task 0 is haiku's to promise, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_order_the_caller_is_checked_before_the_ended_message() {
    let mut store = haiku_in(State::Accepted);
    assert_eq!(
        refused(&mut store, promise(0)),
        "task 0 is haiku's to promise, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_order_a_move_that_applies_from_the_doer_is_added_after_the_checks() {
    let mut store = haiku_in(State::Requested);
    assert_eq!(
        write_as(&mut store, &character("haiku"), promise(0)),
        "task 0: promised"
    );
}

// No such task.

#[test]
fn cli_error_wording_no_such_task_gives_the_range_of_the_tasks_there_are() {
    let mut store = seed(adds(&["a", "b", "c"]));
    assert_eq!(
        refused(&mut store, promise(9)),
        "there is no task 9; the tasks are 0 to 2"
    );
}

#[test]
fn cli_error_wording_no_such_task_with_one_task_says_0_to_0() {
    let mut store = one_in(State::Requested);
    assert_eq!(
        refused(&mut store, promise(9)),
        "there is no task 9; the tasks are 0 to 0"
    );
}

#[test]
fn cli_error_wording_no_such_task_with_two_tasks_says_0_to_1() {
    let mut store = seed(adds(&["a", "b"]));
    assert_eq!(
        refused(&mut store, promise(2)),
        "there is no task 2; the tasks are 0 to 1"
    );
}

#[test]
fn cli_error_wording_no_such_task_prints_numbers_in_digits() {
    let mut store = seed(adds(&["a"; 12]));
    assert_eq!(
        refused(&mut store, promise(25)),
        "there is no task 25; the tasks are 0 to 11"
    );
}

#[test]
fn cli_error_wording_no_such_task_prints_the_largest_number_in_digits() {
    let mut store = one_in(State::Requested);
    assert_eq!(
        refused(&mut store, promise(u64::MAX)),
        "there is no task 18446744073709551615; the tasks are 0 to 0"
    );
}

#[test]
fn cli_error_wording_no_such_task_in_a_store_with_none() {
    let mut store = MemoryStore::new();
    assert_eq!(
        refused(&mut store, promise(9)),
        "there is no task 9; the store has no task yet, and add WHAT makes the first"
    );
}

#[test]
fn cli_error_wording_no_such_task_for_show_in_a_store_with_none() {
    let result = go(
        &mut MemoryStore::new(),
        &Writer::Person,
        Command::Show(id(0)),
    );
    assert_eq!(
        refusal(result),
        "there is no task 0; the store has no task yet, and add WHAT makes the first"
    );
}

#[test]
fn cli_error_wording_no_such_task_for_show_with_tasks() {
    let result = go(
        &mut seed(adds(&["a", "b"])),
        &Writer::Person,
        Command::Show(id(2)),
    );
    assert_eq!(refusal(result), "there is no task 2; the tasks are 0 to 1");
}

#[test]
fn cli_error_wording_no_such_task_for_a_counter() {
    let mut store = one_in(State::Requested);
    assert_eq!(
        refused(&mut store, offer(3, "x")),
        "there is no task 3; the tasks are 0 to 0"
    );
}

#[test]
fn cli_error_wording_no_such_task_for_a_report() {
    let mut store = one_in(State::Requested);
    assert_eq!(
        refused(&mut store, report(3, "x")),
        "there is no task 3; the tasks are 0 to 0"
    );
}

#[test]
fn cli_error_wording_no_such_task_for_a_requesters_move() {
    let mut store = one_in(State::Requested);
    assert_eq!(
        refused(&mut store, withdraw(3)),
        "there is no task 3; the tasks are 0 to 0"
    );
}

#[test]
fn cli_error_wording_no_such_task_for_a_change_of_each_other_kind() {
    let others = [
        lapse(3),
        priority(3, Some(1)),
        Change::GiveTo {
            task: id(3),
            doer: Doer::Person,
        },
        Change::SortAs {
            task: id(3),
            sort: thread_flow_domain::task::Sort::Concrete,
        },
        Change::Spend { task: id(3), ms: 5 },
    ];
    others.into_iter().for_each(|change| {
        let mut store = one_in(State::Requested);
        assert_eq!(
            refused(&mut store, change),
            "there is no task 3; the tasks are 0 to 0"
        );
    });
}

#[test]
fn cli_error_wording_a_link_whose_first_task_is_missing_names_the_first() {
    let mut store = seed(adds(&["a", "b"]));
    assert_eq!(
        refused(&mut store, link(7, Edge::WaitsOn, 0)),
        "there is no task 7; the tasks are 0 to 1"
    );
}

#[test]
fn cli_error_wording_a_link_whose_second_task_is_missing_names_the_second() {
    let mut store = seed(adds(&["a", "b"]));
    assert_eq!(
        refused(&mut store, link(0, Edge::PartOf, 8)),
        "there is no task 8; the tasks are 0 to 1"
    );
}

#[test]
fn cli_error_wording_a_link_with_both_tasks_missing_names_the_first() {
    let mut store = seed(adds(&["a", "b"]));
    assert_eq!(
        refused(&mut store, link(7, Edge::PartOf, 8)),
        "there is no task 7; the tasks are 0 to 1"
    );
}

#[test]
fn cli_error_wording_a_link_in_a_store_with_no_task() {
    let mut store = MemoryStore::new();
    assert_eq!(
        refused(&mut store, link(0, Edge::PartOf, 1)),
        "there is no task 0; the store has no task yet, and add WHAT makes the first"
    );
}

// CLI-who.

#[test]
fn cli_who_a_promise_from_another_caller_is_refused() {
    let mut store = haiku_in(State::Requested);
    assert_eq!(
        refused(&mut store, promise(0)),
        "task 0 is haiku's to promise, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_who_a_decline_from_another_caller_is_refused() {
    let mut store = haiku_in(State::Requested);
    assert_eq!(
        refused_as(&mut store, &character("sonnet"), decline(0)),
        "task 0 is haiku's to decline, and this run is as sonnet; next --doer sonnet lists the tasks that are yours"
    );
}

#[test]
fn cli_who_a_release_from_another_caller_is_refused() {
    let mut store = haiku_in(State::Promised);
    assert_eq!(
        refused(&mut store, release(0)),
        "task 0 is haiku's to release, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_who_a_counter_from_another_caller_is_refused() {
    let mut store = haiku_in(State::Requested);
    assert_eq!(
        refused(&mut store, offer(0, "other")),
        "task 0 is haiku's to counter, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_who_a_report_from_another_caller_is_refused() {
    let mut store = haiku_in(State::Promised);
    assert_eq!(
        refused(&mut store, report(0, "done")),
        "task 0 is haiku's to done, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_who_a_doers_move_in_the_plain_form_of_a_report_is_refused_the_same() {
    let mut store = haiku_in(State::Promised);
    let plain_done = mv(0, Party::Performer, Move::ReportDone);
    assert_eq!(
        refused(&mut store, plain_done),
        "task 0 is haiku's to done, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_who_a_persons_task_called_by_an_character_is_refused() {
    let mut store = one_in(State::Requested);
    assert_eq!(
        refused_as(&mut store, &character("sonnet"), promise(0)),
        "task 0 is person's to promise, and this run is as sonnet; next --doer sonnet lists the tasks that are yours"
    );
}

#[test]
fn cli_who_an_characters_task_called_by_the_person_is_refused_with_the_task_number() {
    let mut store = seed(vec![add("a"), add_for("b", "haiku")]);
    assert_eq!(
        refused(&mut store, promise(1)),
        "task 1 is haiku's to promise, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_who_the_names_are_compared_byte_for_byte() {
    let mut store = haiku_in(State::Requested);
    assert_eq!(
        refused_as(&mut store, &character("Haiku"), promise(0)),
        "task 0 is haiku's to promise, and this run is as Haiku; next --doer Haiku lists the tasks that are yours"
    );
}

#[test]
fn cli_who_a_name_that_only_starts_the_same_is_refused() {
    let mut store = haiku_in(State::Requested);
    assert!(
        refused_as(&mut store, &character("haiku2"), promise(0)).starts_with("task 0 is haiku's")
    );
}

#[test]
fn cli_who_the_doer_character_may_make_its_own_moves() {
    let mut store = haiku_in(State::Requested);
    let haiku = character("haiku");
    assert_eq!(
        write_as(&mut store, &haiku, offer(0, "x")),
        "task 0: countered"
    );
}

#[test]
fn cli_who_the_person_may_make_the_persons_moves() {
    let mut store = one_in(State::Requested);
    assert_eq!(write(&mut store, decline(0)), "task 0: declined");
}

#[test]
fn cli_who_the_doer_character_may_report_its_own_task_done() {
    let mut store = haiku_in(State::Promised);
    let output = write_as(&mut store, &character("haiku"), report(0, "ok"));
    assert_eq!(output, "task 0: reported-done");
}

#[test]
fn cli_who_the_doer_character_may_release_its_own_task() {
    let mut store = haiku_in(State::Promised);
    let output = write_as(&mut store, &character("haiku"), release(0));
    assert_eq!(output, "task 0: released");
}

#[test]
fn cli_who_a_withdraw_passes_from_any_caller() {
    let mut store = haiku_in(State::Requested);
    assert_eq!(
        write_as(&mut store, &character("sonnet"), withdraw(0)),
        "task 0: withdrawn"
    );
}

#[test]
fn cli_who_an_accept_passes_from_any_caller() {
    let mut store = haiku_in(State::Countered);
    assert_eq!(
        write_as(&mut store, &character("sonnet"), accept(0)),
        "task 0: promised"
    );
}

#[test]
fn cli_who_a_reject_passes_from_any_caller() {
    let mut store = haiku_in(State::ReportedDone);
    assert_eq!(
        write_as(&mut store, &character("sonnet"), reject(0)),
        "task 0: promised"
    );
}

#[test]
fn cli_who_an_add_passes_from_any_caller() {
    let mut store = MemoryStore::new();
    let output = write_as(&mut store, &character("sonnet"), add_for("x", "haiku"));
    assert_eq!(output, "task 0: requested");
}

#[test]
fn cli_who_a_link_passes_from_any_caller() {
    let mut store = seed(vec![add_for("a", "haiku"), add_for("b", "haiku")]);
    let output = write_as(&mut store, &character("sonnet"), link(1, Edge::WaitsOn, 0));
    assert_eq!(output, "task 1: waits-on 0");
}

#[test]
fn cli_who_show_passes_from_any_caller() {
    let mut store = haiku_in(State::Requested);
    let result = go(&mut store, &character("sonnet"), Command::Show(id(0)));
    assert!(ok(result).output.starts_with("task 0: work"));
}

#[test]
fn cli_who_next_passes_from_any_caller() {
    let mut store = haiku_in(State::Requested);
    let command = Command::Next {
        doer: None,
        limit: 20,
    };
    let result = go(&mut store, &character("sonnet"), command);
    assert_eq!(ok(result).output, "0 requested haiku: work");
}

// A move that does not apply.

#[test]
fn cli_moves_named_from_requested() {
    let mut store = one_in(State::Requested);
    assert_eq!(
        refused(&mut store, accept(0)),
        "task 0 is requested, so accept does not apply; from requested the doer may promise, decline or counter, and the requester may withdraw"
    );
}

#[test]
fn cli_moves_named_from_countered() {
    let mut store = one_in(State::Countered);
    assert_eq!(
        refused(&mut store, promise(0)),
        "task 0 is countered, so promise does not apply; from countered the requester may accept or withdraw"
    );
}

#[test]
fn cli_moves_named_from_promised() {
    let mut store = one_in(State::Promised);
    assert_eq!(
        refused(&mut store, accept(0)),
        "task 0 is promised, so accept does not apply; from promised the doer may done or release, and the requester may withdraw"
    );
}

#[test]
fn cli_moves_named_from_reported_done() {
    let mut store = one_in(State::ReportedDone);
    assert_eq!(
        refused(&mut store, promise(0)),
        "task 0 is reported-done, so promise does not apply; from reported-done the requester may accept or reject"
    );
}

#[test]
fn cli_moves_named_each_move_is_named_by_its_subcommand() {
    let cases = [
        (State::Promised, promise(0), "promise", FROM_PROMISED),
        (State::Promised, decline(0), "decline", FROM_PROMISED),
        (State::Requested, release(0), "release", FROM_REQUESTED),
        (
            State::ReportedDone,
            withdraw(0),
            "withdraw",
            "from reported-done the requester may accept or reject",
        ),
        (State::Requested, accept(0), "accept", FROM_REQUESTED),
        (State::Requested, reject(0), "reject", FROM_REQUESTED),
        (State::Promised, offer(0, "x"), "counter", FROM_PROMISED),
        (State::Requested, report(0, "x"), "done", FROM_REQUESTED),
    ];
    cases.into_iter().for_each(|(state, change, name, tail)| {
        let from = match state {
            State::Requested => "requested",
            State::Promised => "promised",
            _ => "reported-done",
        };
        let expected = format!("task 0 is {from}, so {name} does not apply; {tail}");
        assert_eq!(refused(&mut one_in(state), change), expected);
    });
}

#[test]
fn cli_moves_named_a_withdraw_applies_from_each_state_that_allows_it() {
    [State::Requested, State::Countered, State::Promised]
        .into_iter()
        .for_each(|state| {
            assert_eq!(write(&mut one_in(state), withdraw(0)), "task 0: withdrawn");
        });
}

#[test]
fn cli_moves_named_a_counter_does_not_apply_from_countered() {
    let mut store = one_in(State::Countered);
    assert_eq!(
        refused(&mut store, offer(0, "again")),
        "task 0 is countered, so counter does not apply; from countered the requester may accept or withdraw"
    );
}

#[test]
fn cli_moves_named_a_report_does_not_apply_from_reported_done() {
    let mut store = one_in(State::ReportedDone);
    assert_eq!(
        refused(&mut store, report(0, "again")),
        "task 0 is reported-done, so done does not apply; from reported-done the requester may accept or reject"
    );
}

#[test]
fn cli_error_wording_a_move_on_each_ended_task_says_it_has_ended() {
    ENDED.into_iter().for_each(|(state, name)| {
        let expected = format!("task 0 is {name}, and no move applies to a task that has ended");
        assert_eq!(refused(&mut one_in(state), promise(0)), expected);
    });
}

#[test]
fn cli_error_wording_a_counter_on_an_ended_task_says_it_has_ended() {
    let mut store = one_in(State::Declined);
    assert_eq!(
        refused(&mut store, offer(0, "x")),
        "task 0 is declined, and no move applies to a task that has ended"
    );
}

#[test]
fn cli_error_wording_a_report_on_an_ended_task_says_it_has_ended() {
    let mut store = one_in(State::Lapsed);
    assert_eq!(
        refused(&mut store, report(0, "x")),
        "task 0 is lapsed, and no move applies to a task that has ended"
    );
}

#[test]
fn cli_error_wording_a_requesters_move_on_an_ended_task_says_it_has_ended() {
    let mut store = one_in(State::Accepted);
    assert_eq!(
        refused(&mut store, withdraw(0)),
        "task 0 is accepted, and no move applies to a task that has ended"
    );
}

#[test]
fn cli_error_wording_the_task_number_is_the_one_asked_for() {
    let mut store = seed(vec![add("a"), add("b"), decline(1)]);
    assert_eq!(
        refused(&mut store, accept(1)),
        "task 1 is declined, and no move applies to a task that has ended"
    );
}

// Links.

fn three() -> MemoryStore {
    seed(adds(&["a", "b", "c"]))
}

#[test]
fn cli_error_wording_a_task_cannot_wait_on_itself() {
    assert_eq!(
        refused(&mut three(), link(2, Edge::WaitsOn, 2)),
        "task 2 cannot wait on itself"
    );
}

#[test]
fn cli_error_wording_a_task_cannot_be_part_of_itself() {
    assert_eq!(
        refused(&mut three(), link(2, Edge::PartOf, 2)),
        "task 2 cannot be part of itself"
    );
}

#[test]
fn cli_error_variants_a_waits_on_link_the_graph_has() {
    let mut store = three();
    write(&mut store, link(2, Edge::WaitsOn, 1));
    assert_eq!(
        refused(&mut store, link(2, Edge::WaitsOn, 1)),
        "task 2 already waits-on task 1"
    );
}

#[test]
fn cli_error_variants_a_part_of_link_the_graph_has() {
    let mut store = three();
    write(&mut store, link(2, Edge::PartOf, 0));
    assert_eq!(
        refused(&mut store, link(2, Edge::PartOf, 0)),
        "task 2 already part-of task 0"
    );
}

#[test]
fn cli_error_wording_a_second_larger_task() {
    let mut store = three();
    write(&mut store, link(2, Edge::PartOf, 0));
    assert_eq!(
        refused(&mut store, link(2, Edge::PartOf, 1)),
        "task 2 is already part of task 0, and a task is part of one larger task"
    );
}

#[test]
fn cli_error_wording_a_second_larger_task_names_the_larger_task_it_has() {
    let mut store = three();
    write(&mut store, link(0, Edge::PartOf, 1));
    assert_eq!(
        refused(&mut store, link(0, Edge::PartOf, 2)),
        "task 0 is already part of task 1, and a task is part of one larger task"
    );
}

#[test]
fn cli_error_wording_a_waits_on_link_that_closes_a_cycle() {
    let mut store = three();
    write(&mut store, link(2, Edge::WaitsOn, 1));
    assert_eq!(
        refused(&mut store, link(1, Edge::WaitsOn, 2)),
        "task 1 waits-on 2 would close a cycle"
    );
}

#[test]
fn cli_error_variants_a_part_of_link_that_closes_a_cycle() {
    let mut store = three();
    write(&mut store, link(2, Edge::PartOf, 1));
    assert_eq!(
        refused(&mut store, link(1, Edge::PartOf, 2)),
        "task 1 part-of 2 would close a cycle"
    );
}

#[test]
fn cli_error_variants_a_cycle_of_both_kinds_is_named_by_the_new_link() {
    let mut store = three();
    write(&mut store, link(2, Edge::PartOf, 1));
    assert_eq!(
        refused(&mut store, link(1, Edge::WaitsOn, 2)),
        "task 1 waits-on 2 would close a cycle"
    );
}

#[test]
fn cli_error_variants_a_waits_on_that_repeats_a_part_of_is_a_new_link() {
    let mut store = three();
    write(&mut store, link(2, Edge::PartOf, 1));
    assert_eq!(
        write(&mut store, link(2, Edge::WaitsOn, 1)),
        "task 2: waits-on 1"
    );
}

// What a change prints, and what it appends.

#[test]
fn cli_says_what_changed_an_add_prints_the_first_task_as_requested() {
    assert_eq!(
        write(&mut MemoryStore::new(), add("x")),
        "task 0: requested"
    );
}

#[test]
fn cli_says_what_changed_an_add_prints_the_new_tasks_number() {
    let mut store = seed(adds(&["a"; 7]));
    assert_eq!(write(&mut store, add("x")), "task 7: requested");
}

#[test]
fn cli_says_what_changed_an_add_with_another_mark_and_doer_prints_the_same() {
    let change = add_as("x", DoneWhen::Check, model("haiku"));
    assert_eq!(write(&mut MemoryStore::new(), change), "task 0: requested");
}

#[test]
fn cli_says_what_changed_a_promise_prints_promised() {
    assert_eq!(
        write(&mut one_in(State::Requested), promise(0)),
        "task 0: promised"
    );
}

#[test]
fn cli_says_what_changed_a_decline_prints_declined() {
    assert_eq!(
        write(&mut one_in(State::Requested), decline(0)),
        "task 0: declined"
    );
}

#[test]
fn cli_says_what_changed_a_release_prints_released() {
    assert_eq!(
        write(&mut one_in(State::Promised), release(0)),
        "task 0: released"
    );
}

#[test]
fn cli_says_what_changed_a_counter_prints_countered() {
    let mut store = seed(vec![add("a"), add("b")]);
    assert_eq!(write(&mut store, offer(1, "x")), "task 1: countered");
}

#[test]
fn cli_says_what_changed_an_accept_of_a_counter_prints_promised() {
    assert_eq!(
        write(&mut one_in(State::Countered), accept(0)),
        "task 0: promised"
    );
}

#[test]
fn cli_says_what_changed_an_accept_of_a_report_prints_accepted() {
    assert_eq!(
        write(&mut one_in(State::ReportedDone), accept(0)),
        "task 0: accepted"
    );
}

#[test]
fn cli_says_what_changed_a_reject_prints_promised() {
    assert_eq!(
        write(&mut one_in(State::ReportedDone), reject(0)),
        "task 0: promised"
    );
}

#[test]
fn cli_says_what_changed_a_report_prints_reported_done() {
    let output = write(&mut one_in(State::Promised), report(0, "ok"));
    assert_eq!(output, "task 0: reported-done");
}

#[test]
fn cli_says_what_changed_a_withdraw_prints_withdrawn() {
    assert_eq!(
        write(&mut one_in(State::Promised), withdraw(0)),
        "task 0: withdrawn"
    );
}

#[test]
fn cli_says_what_changed_a_part_of_link_prints_the_link() {
    assert_eq!(
        write(&mut three(), link(2, Edge::PartOf, 0)),
        "task 2: part-of 0"
    );
}

#[test]
fn cli_says_what_changed_a_waits_on_link_prints_the_link() {
    assert_eq!(
        write(&mut three(), link(2, Edge::WaitsOn, 1)),
        "task 2: waits-on 1"
    );
}

#[test]
fn cli_says_what_changed_a_write_that_works_has_no_note() {
    let result = go(&mut three(), &Writer::Person, Command::Write(add("x")));
    assert_eq!(ok(result).note, None);
}

#[test]
fn cli_state_names_every_state_prints_its_name_letter_for_letter() {
    let names = [
        (State::Requested, "requested"),
        (State::Countered, "countered"),
        (State::Promised, "promised"),
        (State::ReportedDone, "reported-done"),
        (State::Accepted, "accepted"),
        (State::Declined, "declined"),
        (State::Withdrawn, "withdrawn"),
        (State::Released, "released"),
        (State::Lapsed, "lapsed"),
    ];
    names.into_iter().for_each(|(state, name)| {
        assert_eq!(
            show_line(&mut one_in(state), 0, 1),
            format!("state: {name}")
        );
    });
}

#[test]
fn cli_state_names_next_prints_the_state_name_of_a_reported_done_task() {
    let mut store = one_in(State::ReportedDone);
    assert_eq!(
        next_all(&mut store),
        printed("0 reported-done person: work", None)
    );
}

#[test]
fn cli_entry_an_add_appends_one_entry_with_the_caller_the_time_and_the_change() {
    let due = UNIX_EPOCH + Duration::from_secs(99);
    let change = Change::Add {
        terms: Terms {
            what: What::new("draw").expect("a what"),
            by: Some(due),
        },
        done_when: DoneWhen::LargerTask,
        doer: model("haiku"),
    };
    let caller = character("sonnet");
    let mut store = MemoryStore::new();
    let (result, requests) = logged(&mut store, &caller, Command::Write(change.clone()));
    result.expect("the add works");
    let entry = Entry {
        writer: caller,
        at: now(),
        change,
    };
    assert_eq!(requests, [Request::Entries, Request::Append(entry)]);
}

fn appended_by_person(store: &mut MemoryStore, change: Change) -> Vec<Request> {
    let (result, requests) = logged(store, &Writer::Person, Command::Write(change.clone()));
    result.expect("the change works");
    let entry = Entry {
        writer: Writer::Person,
        at: now(),
        change,
    };
    assert_eq!(requests[1], Request::Append(entry));
    requests
}

#[test]
fn cli_entry_a_link_appends_exactly_one_entry() {
    let requests = appended_by_person(&mut three(), link(1, Edge::WaitsOn, 0));
    assert_eq!(requests.len(), 2);
}

#[test]
fn cli_entry_a_move_appends_exactly_one_entry() {
    let requests = appended_by_person(&mut one_in(State::Requested), promise(0));
    assert_eq!(requests.len(), 2);
}

#[test]
fn cli_entry_a_requesters_move_appends_the_requesters_side() {
    let requests = appended_by_person(&mut one_in(State::Countered), accept(0));
    assert_eq!(requests.len(), 2);
}

#[test]
fn cli_entry_a_counter_appends_exactly_one_entry() {
    let requests = appended_by_person(&mut one_in(State::Requested), offer(0, "x"));
    assert_eq!(requests.len(), 2);
}

#[test]
fn cli_entry_a_report_appends_exactly_one_entry() {
    let requests = appended_by_person(&mut one_in(State::Promised), report(0, "ok"));
    assert_eq!(requests.len(), 2);
}

#[test]
fn cli_entry_a_second_run_sees_the_entry_the_first_appended() {
    let mut store = MemoryStore::new();
    write(&mut store, add("x"));
    assert_eq!(write(&mut store, add("y")), "task 1: requested");
}

#[test]
fn cli_error_adds_nothing_a_refused_change_asks_only_for_the_entries() {
    let mut store = one_in(State::Requested);
    let (result, requests) = logged(&mut store, &Writer::Person, Command::Write(accept(0)));
    refusal(result);
    assert_eq!(requests, [Request::Entries]);
}

#[test]
fn cli_error_adds_nothing_a_refusal_for_the_wrong_caller_asks_only_for_the_entries() {
    let mut store = haiku_in(State::Requested);
    let (result, requests) = logged(&mut store, &Writer::Person, Command::Write(promise(0)));
    refusal(result);
    assert_eq!(requests, [Request::Entries]);
}

#[test]
fn cli_error_adds_nothing_a_missing_task_asks_only_for_the_entries() {
    let mut store = MemoryStore::new();
    let (result, requests) = logged(&mut store, &Writer::Person, Command::Write(promise(0)));
    refusal(result);
    assert_eq!(requests, [Request::Entries]);
}

#[test]
fn cli_error_adds_nothing_a_refused_link_asks_only_for_the_entries() {
    let mut store = three();
    let (result, requests) = logged(
        &mut store,
        &Writer::Person,
        Command::Write(link(0, Edge::PartOf, 0)),
    );
    refusal(result);
    assert_eq!(requests, [Request::Entries]);
}

#[test]
fn cli_read_only_show_adds_nothing() {
    let mut store = one_in(State::Requested);
    let (result, requests) = logged(&mut store, &Writer::Person, Command::Show(id(0)));
    ok(result);
    assert_eq!(requests, [Request::Entries]);
}

#[test]
fn cli_read_only_next_adds_nothing() {
    let mut store = one_in(State::Requested);
    let command = Command::Next {
        doer: None,
        limit: 20,
    };
    let (result, requests) = logged(&mut store, &Writer::Person, command);
    ok(result);
    assert_eq!(requests, [Request::Entries]);
}

#[test]
fn cli_read_only_a_show_of_a_missing_task_adds_nothing() {
    let mut store = one_in(State::Requested);
    let (result, requests) = logged(&mut store, &Writer::Person, Command::Show(id(4)));
    refusal(result);
    assert_eq!(requests, [Request::Entries]);
}

// show.

/// The example of `CLI-show`, with the lines that come and go all there.
fn example() -> MemoryStore {
    let mut changes = adds(&[
        "write the screen",
        "pick the colours",
        "pick the font",
        "draw one row",
        "draw the head",
    ]);
    changes.insert(2, add_for("draw the list", "sonnet"));
    changes.extend([promise(1), report(1, "green on white"), accept(1)]);
    changes.extend([promise(2), report(2, "the list draws")]);
    changes.extend([promise(5), report(5, "head ok"), accept(5)]);
    changes.extend([link(2, Edge::PartOf, 0), link(2, Edge::WaitsOn, 3)]);
    changes.extend([link(2, Edge::WaitsOn, 1), link(4, Edge::PartOf, 2)]);
    changes.push(link(5, Edge::PartOf, 2));
    seed(changes)
}

#[test]
fn cli_show_prints_every_line_in_its_order() {
    let expected = [
        "task 2: draw the list",
        "state: reported-done",
        "doer: sonnet",
        "requester: person",
        "done when: person",
        "level: 1",
        "ready: no",
        "result: the list draws",
        "part of 0: write the screen",
        "waits on 3, requested, what: pick the font",
        "waits on 1, accepted, result: green on white",
        "has part 4, requested, what: draw one row",
        "has part 5, accepted, result: head ok",
    ];
    assert_eq!(show(&mut example(), 2), expected.join("\n"));
}

#[test]
fn cli_show_prints_the_seven_lines_of_a_task_with_nothing_else() {
    assert_eq!(
        show(&mut one_in(State::Requested), 0),
        plain(0, "work", "requested", &[])
    );
}

#[test]
fn cli_show_prints_the_number_of_the_task_asked_for() {
    let mut store = seed(adds(&["a", "b"]));
    assert_eq!(show_line(&mut store, 1, 0), "task 1: b");
}

#[test]
fn cli_show_prints_the_characters_name_as_the_doer() {
    assert_eq!(
        show_line(&mut haiku_in(State::Requested), 0, 2),
        "doer: haiku"
    );
}

#[test]
fn cli_show_prints_person_as_the_doer() {
    assert_eq!(
        show_line(&mut one_in(State::Requested), 0, 2),
        "doer: person"
    );
}

#[test]
fn cli_show_prints_the_new_doer_after_a_hand_over() {
    let hand_over = Change::GiveTo {
        task: id(0),
        doer: model("sonnet"),
    };
    let mut store = seed(vec![add("work"), hand_over]);
    assert_eq!(show_line(&mut store, 0, 2), "doer: sonnet");
}

#[test]
fn cli_show_prints_person_as_the_requester_of_a_task_the_person_added() {
    assert_eq!(
        show_line(&mut one_in(State::Requested), 0, 3),
        "requester: person"
    );
}

#[test]
fn task_requester_cli_show_prints_the_writer_of_the_add_as_the_requester() {
    let mut store = seed_by(vec![(character("sonnet"), add("work"))]);
    assert_eq!(show_line(&mut store, 0, 3), "requester: sonnet");
}

#[test]
fn task_requester_each_task_has_the_writer_of_its_own_add() {
    let mut store = seed_by(vec![
        (character("sonnet"), add("a")),
        (Writer::Person, add("b")),
        (character("haiku"), add("c")),
    ]);
    assert_eq!(show_line(&mut store, 0, 3), "requester: sonnet");
    assert_eq!(show_line(&mut store, 1, 3), "requester: person");
    assert_eq!(show_line(&mut store, 2, 3), "requester: haiku");
}

#[test]
fn task_requester_stays_the_same_through_later_entries_by_others() {
    let mut store = seed_by(vec![
        (character("sonnet"), add("work")),
        (character("haiku"), promise(0)),
        (Writer::Person, report(0, "ok")),
    ]);
    assert_eq!(show_line(&mut store, 0, 3), "requester: sonnet");
}

#[test]
fn task_requester_stays_the_same_through_a_hand_over() {
    let hand_over = Change::GiveTo {
        task: id(0),
        doer: Doer::Person,
    };
    let mut store = seed_by(vec![
        (character("sonnet"), add("work")),
        (Writer::Person, hand_over),
    ]);
    assert_eq!(show_line(&mut store, 0, 3), "requester: sonnet");
}

#[test]
fn task_requester_a_run_that_adds_records_the_caller_as_the_requester() {
    let mut store = MemoryStore::new();
    write_as(&mut store, &character("sonnet"), add("work"));
    assert_eq!(show_line(&mut store, 0, 3), "requester: sonnet");
}

#[test]
fn cli_show_prints_the_mark_check() {
    let change = add_as("work", DoneWhen::Check, Doer::Person);
    assert_eq!(show_line(&mut seed(vec![change]), 0, 4), "done when: check");
}

#[test]
fn cli_show_prints_the_mark_larger_task() {
    let change = add_as("work", DoneWhen::LargerTask, Doer::Person);
    assert_eq!(
        show_line(&mut seed(vec![change]), 0, 4),
        "done when: larger-task"
    );
}

#[test]
fn cli_show_prints_the_mark_person() {
    assert_eq!(
        show_line(&mut one_in(State::Requested), 0, 4),
        "done when: person"
    );
}

#[test]
fn cli_show_prints_the_level_of_a_task_at_each_depth() {
    let mut changes = adds(&["a", "b", "c"]);
    changes.extend([link(1, Edge::PartOf, 0), link(2, Edge::PartOf, 1)]);
    let mut store = seed(changes);
    assert_eq!(show_line(&mut store, 0, 5), "level: 0");
    assert_eq!(show_line(&mut store, 1, 5), "level: 1");
    assert_eq!(show_line(&mut store, 2, 5), "level: 2");
}

#[test]
fn cli_show_prints_ready_yes_for_a_task_with_nothing_to_wait_on() {
    assert_eq!(show_line(&mut one_in(State::Promised), 0, 6), "ready: yes");
}

#[test]
fn cli_show_prints_ready_no_for_a_task_that_has_ended() {
    assert_eq!(show_line(&mut one_in(State::Declined), 0, 6), "ready: no");
}

#[test]
fn cli_show_prints_ready_no_for_a_task_that_waits_on_one_not_accepted() {
    let mut store = seed(vec![add("a"), add("b"), link(0, Edge::WaitsOn, 1)]);
    assert_eq!(show_line(&mut store, 0, 6), "ready: no");
}

#[test]
fn cli_show_prints_ready_yes_for_a_task_that_waits_on_an_accepted_one() {
    let mut changes = vec![add("a"), add("b"), link(0, Edge::WaitsOn, 1)];
    changes.extend(path(1, State::Accepted));
    assert_eq!(show_line(&mut seed(changes), 0, 6), "ready: yes");
}

#[test]
fn cli_show_prints_the_offer_while_the_state_is_countered() {
    let mut store = seed(vec![add("work"), offer(0, "other terms")]);
    assert_eq!(
        show(&mut store, 0),
        plain(0, "work", "countered", &["offer: other terms"])
    );
}

#[test]
fn cli_show_prints_no_offer_line_when_the_state_is_not_countered() {
    let mut store = one_in(State::Promised);
    assert_eq!(show(&mut store, 0), plain(0, "work", "promised", &[]));
}

#[test]
fn cli_show_prints_the_terms_in_force_and_no_offer_after_the_counter_is_accepted() {
    let mut store = seed(vec![add("work"), offer(0, "other terms"), accept(0)]);
    assert_eq!(
        show(&mut store, 0),
        plain(0, "other terms", "promised", &[])
    );
}

#[test]
fn cli_show_prints_no_offer_line_after_the_counter_is_withdrawn() {
    let mut store = seed(vec![add("work"), offer(0, "other terms"), withdraw(0)]);
    assert_eq!(
        show(&mut store, 0),
        plain(0, "work", "withdrawn", &[]).replace("ready: yes", "ready: no")
    );
}

#[test]
fn cli_show_prints_the_result_when_the_task_has_one() {
    let mut store = one_in(State::ReportedDone);
    assert_eq!(
        show(&mut store, 0),
        plain(0, "work", "reported-done", &["result: done it"])
    );
}

#[test]
fn cli_show_prints_the_result_after_a_reject_has_made_the_task_promised() {
    let mut store = seed(vec![add("work"), promise(0), report(0, "first"), reject(0)]);
    assert_eq!(
        show(&mut store, 0),
        plain(0, "work", "promised", &["result: first"])
    );
}

#[test]
fn cli_show_prints_the_later_result_after_a_second_report() {
    let changes = vec![
        add("work"),
        promise(0),
        report(0, "first"),
        reject(0),
        report(0, "second"),
    ];
    assert_eq!(
        show(&mut seed(changes), 0),
        plain(0, "work", "reported-done", &["result: second"])
    );
}

#[test]
fn cli_show_prints_no_result_line_for_a_task_without_a_result() {
    let mut store = one_in(State::Promised);
    assert_eq!(show(&mut store, 0), plain(0, "work", "promised", &[]));
}

fn chain() -> MemoryStore {
    let mut changes = adds(&["top", "middle", "bottom"]);
    changes.extend([link(2, Edge::PartOf, 1), link(1, Edge::PartOf, 0)]);
    seed(changes)
}

#[test]
fn cli_show_prints_a_part_of_line_for_each_larger_task_nearest_first() {
    assert_eq!(
        show(&mut chain(), 2),
        plain(
            2,
            "bottom",
            "requested",
            &["part of 1: middle", "part of 0: top"]
        )
        .replace("level: 0", "level: 2")
    );
}

#[test]
fn cli_show_prints_one_part_of_line_for_a_task_one_level_down() {
    assert_eq!(
        show(&mut chain(), 1),
        plain(
            1,
            "middle",
            "requested",
            &["part of 0: top", "has part 2, requested, what: bottom"],
        )
        .replace("level: 0", "level: 1")
    );
}

#[test]
fn cli_show_prints_a_waits_on_line_with_the_result_of_the_task_waited_on() {
    let mut changes = vec![add("a"), add("b"), link(0, Edge::WaitsOn, 1)];
    changes.extend(path(1, State::Accepted));
    let line = last_line(&show(&mut seed(changes), 0));
    assert_eq!(line, "waits on 1, accepted, result: done it");
}

#[test]
fn cli_show_prints_a_waits_on_line_with_what_when_there_is_no_result() {
    let mut changes = vec![add("a"), add("b"), link(0, Edge::WaitsOn, 1)];
    changes.extend(path(1, State::Promised));
    let line = last_line(&show(&mut seed(changes), 0));
    assert_eq!(line, "waits on 1, promised, what: b");
}

#[test]
fn cli_show_prints_waits_on_lines_in_the_order_linked() {
    let mut changes = adds(&["a", "b", "c"]);
    changes.extend([link(0, Edge::WaitsOn, 2), link(0, Edge::WaitsOn, 1)]);
    let output = show(&mut seed(changes), 0);
    let lines: Vec<&str> = output.lines().skip(7).collect();
    assert_eq!(
        lines,
        [
            "waits on 2, requested, what: c",
            "waits on 1, requested, what: b"
        ]
    );
}

#[test]
fn cli_show_prints_a_has_part_line_with_what_when_the_part_has_no_result() {
    let mut store = seed(vec![add("a"), add("b"), link(1, Edge::PartOf, 0)]);
    assert_eq!(
        last_line(&show(&mut store, 0)),
        "has part 1, requested, what: b"
    );
}

#[test]
fn cli_show_prints_a_has_part_line_with_the_result_when_the_part_has_one() {
    let mut changes = vec![add("a"), add("b"), link(1, Edge::PartOf, 0)];
    changes.extend(path(1, State::ReportedDone));
    let line = last_line(&show(&mut seed(changes), 0));
    assert_eq!(line, "has part 1, reported-done, result: done it");
}

#[test]
fn cli_show_prints_has_part_lines_in_the_order_linked() {
    let mut changes = adds(&["a", "b", "c"]);
    changes.extend([link(2, Edge::PartOf, 0), link(1, Edge::PartOf, 0)]);
    let output = show(&mut seed(changes), 0);
    let lines: Vec<&str> = output.lines().skip(7).collect();
    assert_eq!(
        lines,
        [
            "has part 2, requested, what: c",
            "has part 1, requested, what: b"
        ]
    );
}

#[test]
fn cli_show_prints_no_line_for_a_task_that_waits_on_this_one() {
    let mut store = seed(vec![add("a"), add("b"), link(1, Edge::WaitsOn, 0)]);
    assert_eq!(show(&mut store, 0), plain(0, "a", "requested", &[]));
}

#[test]
fn cli_show_prints_no_part_of_line_for_a_task_that_has_a_part() {
    let mut store = seed(vec![add("a"), add("b"), link(1, Edge::PartOf, 0)]);
    assert!(!show(&mut store, 0).contains("part of"));
}

#[test]
fn cli_show_prints_the_parts_of_this_task_and_not_the_parts_of_its_parts() {
    let output = show(&mut chain(), 0);
    assert_eq!(last_line(&output), "has part 1, requested, what: middle");
    assert_eq!(output.lines().count(), 8);
}

#[test]
fn cli_show_has_no_line_break_after_the_last_line() {
    assert!(!show(&mut one_in(State::Requested), 0).ends_with('\n'));
}

// Text.

#[test]
fn cli_one_line_text_a_backslash_prints_as_two() {
    let mut store = seed(vec![add("x\\y")]);
    assert_eq!(show_line(&mut store, 0, 0), r"task 0: x\\y");
}

#[test]
fn cli_one_line_text_a_line_break_prints_as_backslash_n() {
    let mut store = seed(vec![add("x\ny")]);
    assert_eq!(show_line(&mut store, 0, 0), r"task 0: x\ny");
}

#[test]
fn cli_one_line_text_a_tab_prints_as_backslash_t() {
    let mut store = seed(vec![add("x\ty")]);
    assert_eq!(show_line(&mut store, 0, 0), r"task 0: x\ty");
}

#[test]
fn cli_one_line_text_a_backslash_and_a_letter_n_print_as_two_backslashes_and_n() {
    let mut store = seed(vec![add(r"x\ny")]);
    assert_eq!(show_line(&mut store, 0, 0), r"task 0: x\\ny");
}

#[test]
fn cli_one_line_text_a_text_of_all_three_prints_in_the_task_line() {
    let mut store = seed(vec![add(RAW)]);
    assert_eq!(show_line(&mut store, 0, 0), format!("task 0: {ESCAPED}"));
}

#[test]
fn cli_one_line_text_prints_in_the_offer() {
    let mut store = seed(vec![add("work"), offer(0, RAW)]);
    assert_eq!(last_line(&show(&mut store, 0)), format!("offer: {ESCAPED}"));
}

#[test]
fn cli_one_line_text_prints_in_the_result() {
    let mut store = seed(vec![add("work"), promise(0), report(0, RAW)]);
    assert_eq!(
        last_line(&show(&mut store, 0)),
        format!("result: {ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_prints_in_the_part_of_line() {
    let mut store = seed(vec![add(RAW), add("b"), link(1, Edge::PartOf, 0)]);
    let expected = format!("part of 0: {ESCAPED}");
    assert_eq!(last_line(&show(&mut store, 1)), expected);
}

#[test]
fn cli_one_line_text_prints_in_a_waits_on_what() {
    let mut store = seed(vec![add("a"), add(RAW), link(0, Edge::WaitsOn, 1)]);
    let expected = format!("waits on 1, requested, what: {ESCAPED}");
    assert_eq!(last_line(&show(&mut store, 0)), expected);
}

#[test]
fn cli_one_line_text_prints_in_a_waits_on_result() {
    let mut changes = vec![add("a"), add("b"), link(0, Edge::WaitsOn, 1)];
    changes.extend([promise(1), report(1, RAW)]);
    let expected = format!("waits on 1, reported-done, result: {ESCAPED}");
    assert_eq!(last_line(&show(&mut seed(changes), 0)), expected);
}

#[test]
fn cli_one_line_text_prints_in_a_has_part_what() {
    let mut store = seed(vec![add("a"), add(RAW), link(1, Edge::PartOf, 0)]);
    let expected = format!("has part 1, requested, what: {ESCAPED}");
    assert_eq!(last_line(&show(&mut store, 0)), expected);
}

#[test]
fn cli_one_line_text_prints_in_a_has_part_result() {
    let mut changes = vec![add("a"), add("b"), link(1, Edge::PartOf, 0)];
    changes.extend([promise(1), report(1, RAW)]);
    let expected = format!("has part 1, reported-done, result: {ESCAPED}");
    assert_eq!(last_line(&show(&mut seed(changes), 0)), expected);
}

#[test]
fn cli_one_line_text_prints_in_a_next_line() {
    let mut store = seed(vec![add(RAW)]);
    let expected = printed(&format!("0 requested person: {ESCAPED}"), None);
    assert_eq!(next_all(&mut store), expected);
}

// next.

#[test]
fn cli_next_prints_each_line_as_number_state_doer_and_text() {
    let mut store = seed(vec![add_for("pick the colours", "haiku"), promise(0)]);
    assert_eq!(
        next_all(&mut store),
        printed("0 promised haiku: pick the colours", None)
    );
}

#[test]
fn cli_next_prints_the_persons_tasks_with_person_as_the_doer() {
    let mut store = seed(vec![add("write the screen")]);
    assert_eq!(
        next_all(&mut store),
        printed("0 requested person: write the screen", None)
    );
}

#[test]
fn cli_next_joins_its_lines_with_a_line_break_and_none_after_the_last() {
    let mut store = seed(adds(&["a", "b"]));
    assert_eq!(
        next_all(&mut store),
        printed("0 requested person: a\n1 requested person: b", None)
    );
}

#[test]
fn cli_next_leaves_out_a_task_that_waits_on_one_not_accepted() {
    let mut store = seed(vec![add("a"), add("b"), link(0, Edge::WaitsOn, 1)]);
    assert_eq!(next_all(&mut store), printed("1 requested person: b", None));
}

#[test]
fn cli_next_lists_a_task_whose_waited_on_task_is_accepted() {
    let mut changes = vec![add("a"), add("b"), link(0, Edge::WaitsOn, 1)];
    changes.extend(path(1, State::Accepted));
    assert_eq!(
        next_all(&mut seed(changes)),
        printed("0 requested person: a", None)
    );
}

#[test]
fn cli_next_leaves_out_a_task_that_has_ended() {
    let mut store = seed(vec![add("a"), add("b"), decline(0)]);
    assert_eq!(next_all(&mut store), printed("1 requested person: b", None));
}

#[test]
fn cli_next_orders_by_own_priority_larger_first_and_none_last() {
    let mut changes = adds(&["a", "b", "c", "d", "e"]);
    changes.extend([
        priority(0, Some(1)),
        priority(1, Some(5)),
        priority(2, Some(-3)),
        priority(4, Some(0)),
    ]);
    // Zero and above first, the larger before the smaller; then none; then
    // below zero (C-pass-keys, Nov 21).
    let expected = [
        "1 requested person: b",
        "0 requested person: a",
        "4 requested person: e",
        "3 requested person: d",
        "2 requested person: c",
    ];
    assert_eq!(
        next_all(&mut seed(changes)),
        printed(&expected.join("\n"), None)
    );
}

#[test]
fn cli_next_puts_the_task_more_tasks_wait_on_first_between_equals() {
    let mut changes = adds(&["a", "b", "c"]);
    changes.extend([link(2, Edge::WaitsOn, 1)]);
    assert_eq!(
        next_all(&mut seed(changes)),
        printed("1 requested person: b\n0 requested person: a", None)
    );
}

#[test]
fn cli_next_puts_the_earlier_added_task_first_between_equals_again() {
    let mut store = seed(adds(&["a", "b", "c"]));
    let output = next_all(&mut store).output;
    assert_eq!(
        output,
        "0 requested person: a\n1 requested person: b\n2 requested person: c"
    );
}

#[test]
fn cli_next_puts_a_priority_before_the_count_of_tasks_waiting() {
    let mut changes = adds(&["a", "b", "c"]);
    changes.extend([link(2, Edge::WaitsOn, 1), priority(0, Some(1))]);
    assert_eq!(
        next_all(&mut seed(changes)),
        printed("0 requested person: a\n1 requested person: b", None)
    );
}

#[test]
fn cli_next_with_a_doer_prints_only_that_doers_tasks() {
    let mut store = seed(vec![
        add("a"),
        add_for("b", "haiku"),
        add_for("c", "sonnet"),
    ]);
    assert_eq!(
        next_for(&mut store, Some(model("haiku")), 20),
        printed("1 requested haiku: b", None)
    );
}

#[test]
fn cli_next_with_the_doer_person_prints_only_the_persons_tasks() {
    let mut store = seed(vec![add_for("a", "haiku"), add("b")]);
    assert_eq!(
        next_for(&mut store, Some(Doer::Person), 20),
        printed("1 requested person: b", None)
    );
}

#[test]
fn cli_next_without_a_doer_prints_every_doers_tasks() {
    let mut store = seed(vec![add("a"), add_for("b", "haiku")]);
    assert_eq!(
        next_all(&mut store),
        printed("0 requested person: a\n1 requested haiku: b", None)
    );
}

#[test]
fn cli_next_prints_the_first_limit_lines() {
    let mut store = seed(adds(&["a", "b", "c"]));
    assert_eq!(
        next_for(&mut store, None, 2).output,
        "0 requested person: a\n1 requested person: b"
    );
}

#[test]
fn cli_next_prints_one_line_with_a_limit_of_one() {
    let mut store = seed(adds(&["a", "b"]));
    assert_eq!(
        next_for(&mut store, None, 1).output,
        "0 requested person: a"
    );
}

#[test]
fn cli_next_notes_the_count_left_out_and_the_count_of_every_task() {
    let mut store = seed(adds(&["a", "b", "c"]));
    assert_eq!(
        next_for(&mut store, None, 2).note.as_deref(),
        Some("1 more tasks are ready; --limit 3 shows them all")
    );
}

#[test]
fn cli_next_notes_two_left_out_with_a_limit_of_one() {
    let mut store = seed(adds(&["a", "b", "c"]));
    assert_eq!(
        next_for(&mut store, None, 1).note.as_deref(),
        Some("2 more tasks are ready; --limit 3 shows them all")
    );
}

#[test]
fn cli_next_notes_nothing_when_the_lines_are_exactly_the_limit() {
    let mut store = seed(adds(&["a", "b", "c"]));
    assert_eq!(next_for(&mut store, None, 3).note, None);
}

#[test]
fn cli_next_notes_nothing_when_the_lines_are_fewer_than_the_limit() {
    let mut store = seed(adds(&["a", "b", "c"]));
    assert_eq!(next_for(&mut store, None, 4).note, None);
}

#[test]
fn cli_next_notes_nothing_with_one_line_and_the_limit_one() {
    let mut store = seed(adds(&["a"]));
    assert_eq!(
        next_for(&mut store, None, 1),
        printed("0 requested person: a", None)
    );
}

#[test]
fn cli_next_notes_the_count_of_the_doers_tasks_when_a_doer_is_given() {
    let mut store = seed(vec![
        add_for("a", "haiku"),
        add("b"),
        add_for("c", "haiku"),
        add_for("d", "haiku"),
    ]);
    assert_eq!(
        next_for(&mut store, Some(model("haiku")), 1),
        printed(
            "0 requested haiku: a",
            Some("2 more tasks are ready; --limit 3 shows them all")
        )
    );
}

#[test]
fn cli_next_notes_nothing_when_a_doers_tasks_fit_the_limit_and_others_do_not() {
    let mut store = seed(vec![add_for("a", "haiku"), add("b"), add("c")]);
    assert_eq!(next_for(&mut store, Some(model("haiku")), 1).note, None);
}

#[test]
fn cli_next_notes_that_no_task_is_ready_with_an_empty_output() {
    let mut store = seed(vec![add("a"), decline(0)]);
    assert_eq!(next_all(&mut store), printed("", Some("no task is ready")));
}

#[test]
fn cli_next_notes_that_no_task_is_ready_in_a_store_with_no_task() {
    assert_eq!(
        next_all(&mut MemoryStore::new()),
        printed("", Some("no task is ready"))
    );
}

#[test]
fn cli_next_notes_that_no_task_is_ready_for_the_doer_given() {
    let mut store = seed(vec![add("a")]);
    assert_eq!(
        next_for(&mut store, Some(model("haiku")), 20),
        printed("", Some("no task is ready for haiku"))
    );
}

#[test]
fn cli_next_notes_that_no_task_is_ready_for_person() {
    let mut store = seed(vec![add_for("a", "haiku")]);
    assert_eq!(
        next_for(&mut store, Some(Doer::Person), 20),
        printed("", Some("no task is ready for person"))
    );
}

#[test]
fn cli_next_notes_that_no_task_is_ready_for_a_doer_whose_tasks_have_ended() {
    let mut store = seed(vec![add_for("a", "haiku"), decline(0), add("b")]);
    assert_eq!(
        next_for(&mut store, Some(model("haiku")), 20),
        printed("", Some("no task is ready for haiku"))
    );
}

// Control characters in texts, names, paths, and reasons.

/// A carriage return, an escape, NUL, DEL, U+0085, a backslash, a line break
/// and a tab, and how they print.
const CTRL: &str = "a\r\u{1b}\u{0}\u{7f}\u{85}\\\n\tz";
const CTRL_ESCAPED: &str = r"a\r\u{1b}\u{0}\u{7f}\u{85}\\\n\tz";

#[test]
fn cli_one_line_text_each_control_character_prints_by_its_code() {
    let cases = [
        ('\r', r"\r"),
        ('\u{1b}', r"\u{1b}"),
        ('\u{0}', r"\u{0}"),
        ('\u{7f}', r"\u{7f}"),
        ('\u{85}', r"\u{85}"),
        ('\u{1}', r"\u{1}"),
        ('\u{9f}', r"\u{9f}"),
    ];
    cases.into_iter().for_each(|(ch, printed)| {
        let mut store = seed(vec![add(&format!("x{ch}y"))]);
        assert_eq!(show_line(&mut store, 0, 0), format!("task 0: x{printed}y"));
    });
}

#[test]
fn cli_one_line_text_a_text_of_every_kind_of_character_prints_in_the_task_line() {
    let mut store = seed(vec![add(CTRL)]);
    assert_eq!(
        show_line(&mut store, 0, 0),
        format!("task 0: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_stored_offer_with_control_characters_prints_as_one_line() {
    let mut store = seed(vec![add("work"), offer(0, CTRL)]);
    assert_eq!(
        last_line(&show(&mut store, 0)),
        format!("offer: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_stored_result_with_control_characters_prints_as_one_line() {
    let mut store = seed(vec![add("work"), promise(0), report(0, CTRL)]);
    assert_eq!(
        last_line(&show(&mut store, 0)),
        format!("result: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_larger_tasks_text_with_control_characters_prints_as_one_line() {
    let mut store = seed(vec![add(CTRL), add("b"), link(1, Edge::PartOf, 0)]);
    assert_eq!(
        last_line(&show(&mut store, 1)),
        format!("part of 0: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_waited_on_what_with_control_characters_prints_as_one_line() {
    let mut store = seed(vec![add("a"), add(CTRL), link(0, Edge::WaitsOn, 1)]);
    assert_eq!(
        last_line(&show(&mut store, 0)),
        format!("waits on 1, requested, what: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_waited_on_result_with_control_characters_prints_as_one_line() {
    let mut changes = vec![add("a"), add("b"), link(0, Edge::WaitsOn, 1)];
    changes.extend([promise(1), report(1, CTRL)]);
    assert_eq!(
        last_line(&show(&mut seed(changes), 0)),
        format!("waits on 1, reported-done, result: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_parts_what_with_control_characters_prints_as_one_line() {
    let mut store = seed(vec![add("a"), add(CTRL), link(1, Edge::PartOf, 0)]);
    assert_eq!(
        last_line(&show(&mut store, 0)),
        format!("has part 1, requested, what: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_parts_result_with_control_characters_prints_as_one_line() {
    let mut changes = vec![add("a"), add("b"), link(1, Edge::PartOf, 0)];
    changes.extend([promise(1), report(1, CTRL)]);
    assert_eq!(
        last_line(&show(&mut seed(changes), 0)),
        format!("has part 1, reported-done, result: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_next_line_prints_a_text_with_control_characters_as_one_line() {
    let mut store = seed(vec![add(CTRL)]);
    assert_eq!(
        next_all(&mut store).output,
        format!("0 requested person: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_doers_name_with_control_characters_prints_in_show() {
    let mut store = seed(vec![add_for("work", CTRL)]);
    assert_eq!(show_line(&mut store, 0, 2), format!("doer: {CTRL_ESCAPED}"));
}

#[test]
fn cli_one_line_text_a_requesters_name_with_control_characters_prints_in_show() {
    let mut store = seed_by(vec![(character(CTRL), add("work"))]);
    assert_eq!(
        show_line(&mut store, 0, 3),
        format!("requester: {CTRL_ESCAPED}")
    );
}

#[test]
fn cli_one_line_text_a_doers_name_with_control_characters_prints_in_next() {
    let mut store = seed(vec![add_for("x", CTRL)]);
    assert_eq!(
        next_all(&mut store).output,
        format!("0 requested {CTRL_ESCAPED}: x")
    );
}

#[test]
fn cli_next_notes_a_doers_name_with_control_characters_prints_as_one_line() {
    let mut store = MemoryStore::new();
    assert_eq!(
        next_for(&mut store, Some(model(CTRL)), 20).note,
        Some(format!("no task is ready for {CTRL_ESCAPED}"))
    );
}

#[test]
fn cli_who_a_doers_name_with_control_characters_prints_as_one_line() {
    let mut store = seed(vec![add_for("work", CTRL)]);
    assert_eq!(
        refused(&mut store, promise(0)),
        format!(
            "task 0 is {CTRL_ESCAPED}'s to promise, and this run is as person; next --doer person lists the tasks that are yours"
        )
    );
}

#[test]
fn cli_who_a_callers_name_with_control_characters_prints_as_one_line_twice() {
    let mut store = haiku_in(State::Requested);
    assert_eq!(
        refused_as(&mut store, &character(CTRL), promise(0)),
        format!(
            "task 0 is haiku's to promise, and this run is as {CTRL_ESCAPED}; next --doer {CTRL_ESCAPED} lists the tasks that are yours"
        )
    );
}

#[test]
fn cli_who_a_caller_whose_name_equals_a_doers_with_control_characters_passes() {
    let mut store = seed(vec![add_for("work", CTRL)]);
    assert_eq!(
        write_as(&mut store, &character(CTRL), promise(0)),
        "task 0: promised"
    );
}

#[test]
fn cli_exit_status_did_not_open_prints_a_path_with_a_line_break_as_one_line() {
    let why = io::Error::other("no");
    assert_eq!(
        did_not_open("/tmp/a\nb\u{1b}c.db", &why).message(),
        r"the store at /tmp/a\nb\u{1b}c.db did not open: no; tell the person"
    );
}

#[test]
fn cli_exit_status_did_not_open_prints_a_backslash_in_a_path_as_itself() {
    let why = io::Error::other("no");
    assert_eq!(
        did_not_open(r"C:\tmp\x.db", &why).message(),
        r"the store at C:\tmp\x.db did not open: no; tell the person"
    );
}

#[test]
fn cli_exit_status_did_not_open_prints_a_reason_with_control_characters_as_one_line() {
    let why = io::Error::other("bad\r\n\u{0}\\x");
    assert_eq!(
        did_not_open("p", &why).message(),
        r"the store at p did not open: bad\r\n\u{0}\x; tell the person"
    );
}

/// A store that fails with `reason`, on a read or on a write.
struct Broken {
    reason: &'static str,
    on_append: bool,
}

impl Store for Broken {
    fn append(&mut self, _entry: &Entry) -> io::Result<()> {
        Err(io::Error::other(self.reason))
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        if self.on_append {
            Ok(Vec::new())
        } else {
            Err(io::Error::other(self.reason))
        }
    }
}

#[test]
fn cli_exit_status_a_reason_on_a_read_prints_control_characters_and_backslashes() {
    let mut store = Broken {
        reason: "x\ny\u{1b}\\z",
        on_append: false,
    };
    let result = go(&mut store, &Writer::Person, Command::Show(id(0)));
    assert_eq!(
        store_failure(result),
        r"the store failed: x\ny\u{1b}\z; tell the person"
    );
}

#[test]
fn cli_exit_status_a_reason_on_a_write_prints_control_characters_and_backslashes() {
    let mut store = Broken {
        reason: "x\ty\u{7f}\\z",
        on_append: true,
    };
    let result = go(&mut store, &Writer::Person, Command::Write(add("w")));
    assert_eq!(
        store_failure(result),
        r"the store failed: x\ty\u{7f}\z; tell the person"
    );
}

// A plain move that is a report.

fn plain_report(task: u64, by: Party) -> Change {
    mv(task, by, Move::ReportDone)
}

fn stored_plain_report(by: Party) -> String {
    bad_entry(vec![add("work"), promise(0), plain_report(0, by)])
}

#[test]
fn cli_error_variants_a_stored_plain_report_by_the_performer_is_reported_whole() {
    assert_eq!(
        stored_plain_report(Party::Performer),
        "entry 2 of the store does not apply: task 0 cannot take a report as a plain move; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_variants_a_stored_plain_report_by_the_requester_is_reported_whole() {
    assert_eq!(
        stored_plain_report(Party::Requester),
        "entry 2 of the store does not apply: task 0 cannot take a report as a plain move; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_variants_a_stored_plain_report_names_its_task_and_place() {
    let changes = vec![
        add("a"),
        add("b"),
        promise(1),
        plain_report(1, Party::Performer),
    ];
    assert_eq!(
        bad_entry(changes),
        "entry 3 of the store does not apply: task 1 cannot take a report as a plain move; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_variants_a_plain_report_by_the_performer_is_refused() {
    let mut store = one_in(State::Promised);
    assert_eq!(
        refused(&mut store, plain_report(0, Party::Performer)),
        "task 0 cannot take a report as a plain move"
    );
}

#[test]
fn cli_error_variants_a_plain_report_by_the_requester_is_refused() {
    let mut store = one_in(State::Promised);
    assert_eq!(
        refused(&mut store, plain_report(0, Party::Requester)),
        "task 0 cannot take a report as a plain move"
    );
}

#[test]
fn cli_error_variants_a_plain_report_is_refused_whatever_the_state() {
    let mut store = one_in(State::Requested);
    assert_eq!(
        refused(&mut store, plain_report(0, Party::Performer)),
        "task 0 cannot take a report as a plain move"
    );
}

#[test]
fn cli_error_variants_a_plain_report_names_a_missing_task_first() {
    let mut store = one_in(State::Promised);
    assert_eq!(
        refused(&mut store, plain_report(4, Party::Performer)),
        "there is no task 4; the tasks are 0 to 0"
    );
}

#[test]
fn cli_error_variants_a_plain_report_from_another_caller_is_refused_by_cli_who_first() {
    let mut store = haiku_in(State::Promised);
    assert_eq!(
        refused(&mut store, plain_report(0, Party::Performer)),
        "task 0 is haiku's to done, and this run is as person; next --doer person lists the tasks that are yours"
    );
}

#[test]
fn cli_error_variants_a_plain_report_by_the_doer_character_is_refused_as_a_plain_move() {
    let mut store = haiku_in(State::Promised);
    let change = plain_report(0, Party::Performer);
    assert_eq!(
        refused_as(&mut store, &character("haiku"), change),
        "task 0 cannot take a report as a plain move"
    );
}

#[test]
fn cli_tasks_a_refused_plain_report_appends_nothing() {
    let mut store = one_in(State::Promised);
    let change = plain_report(0, Party::Performer);
    let (result, requests) = logged(&mut store, &Writer::Person, Command::Write(change));
    refusal(result);
    assert_eq!(requests, [Request::Entries]);
}

#[test]
fn cli_tasks_a_refused_plain_report_leaves_the_task_as_it_was() {
    let mut store = one_in(State::Promised);
    refused(&mut store, plain_report(0, Party::Performer));
    assert_eq!(show(&mut store, 0), plain(0, "work", "promised", &[]));
}

#[test]
fn cli_error_variants_a_stored_plain_report_on_a_missing_task_names_the_task_first() {
    let changes = vec![add("work"), plain_report(9, Party::Performer)];
    assert_eq!(
        bad_entry(changes),
        "entry 1 of the store does not apply: there is no task 9; no run can work until someone repairs the store; tell the person"
    );
}

#[test]
fn cli_error_variants_a_stored_plain_report_in_a_store_with_no_task_names_the_task_first() {
    assert_eq!(
        bad_entry(vec![plain_report(9, Party::Requester)]),
        "entry 0 of the store does not apply: there is no task 9; no run can work until someone repairs the store; tell the person"
    );
}

// The note of `next` when over 1,000 tasks are ready.

/// A store with `persons` ready tasks of the person's, then `haikus` of haiku's.
fn crowd(persons: usize, haikus: usize) -> MemoryStore {
    let mut changes: Vec<Change> = (0..persons).map(|_| add("p")).collect();
    changes.extend((0..haikus).map(|_| add_for("h", "haiku")));
    seed(changes)
}

fn note_of(store: &mut MemoryStore, doer: Option<Doer>, limit: usize) -> Option<String> {
    next_for(store, doer, limit).note
}

#[test]
fn cli_next_notes_over_a_thousand_ready_with_the_largest_limit_names_the_largest_limit() {
    let printed = next_for(&mut crowd(1001, 0), None, 1000);
    assert_eq!(printed.output.lines().count(), 1000);
    assert_eq!(
        printed.note.as_deref(),
        Some("1 more tasks are ready; the largest --limit is 1000")
    );
}

#[test]
fn cli_next_notes_over_a_thousand_ready_with_the_default_limit_names_the_largest_limit() {
    assert_eq!(
        note_of(&mut crowd(1001, 0), None, 20).as_deref(),
        Some("981 more tasks are ready; the largest --limit is 1000")
    );
}

#[test]
fn cli_next_notes_exactly_a_thousand_ready_still_says_the_limit_that_shows_them_all() {
    assert_eq!(
        note_of(&mut crowd(1000, 0), None, 20).as_deref(),
        Some("980 more tasks are ready; --limit 1000 shows them all")
    );
}

#[test]
fn cli_next_notes_over_a_thousand_of_a_doers_ready_tasks_counts_only_that_doers() {
    let note = note_of(&mut crowd(1100, 1001), Some(model("haiku")), 20);
    assert_eq!(
        note.as_deref(),
        Some("981 more tasks are ready; the largest --limit is 1000")
    );
}

#[test]
fn cli_next_notes_a_doer_with_few_ready_tasks_gets_the_limit_that_shows_them_all() {
    let note = note_of(&mut crowd(1100, 30), Some(model("haiku")), 20);
    assert_eq!(
        note.as_deref(),
        Some("10 more tasks are ready; --limit 30 shows them all")
    );
}
