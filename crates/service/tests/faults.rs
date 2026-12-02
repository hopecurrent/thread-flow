// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Unit tests for the core's faults: what goes wrong reaches the person on
//! the card and on the status screen, and the core discards no failure.

mod common;

use common::{
    Kit, Op, assistant_entry, kit, kit_up, kit_with, kit_with_source, message_entry, settings_with,
    user_entry,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use thread_flow_ports::host::{Ending, FromHost};
use thread_flow_protocol::{
    Action, ActionKind, DoerChoice, ErrorKind, Fault, FaultKind, Intent, LIMITS, LineWriter,
    LogLine, Part, Permission, RunState, StateName, Status, View, ViewRef,
};
use thread_flow_service::fakes::FakeSource;
use thread_flow_service::permissions::Permissions;
use thread_flow_service::runs::run_id;

const SESSION: &str = "/data/sessions/card-0.jsonl";

/// A core whose host is up, with one character's card at work: card 0.
fn working() -> (Kit, u64) {
    let mut kit = kit_with(settings_with(Permissions::for_a_new_character()));
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    assert_eq!(kit.started(), vec![run_id(card)]);
    (kit, card)
}

/// The same, with its session ending in a model request that failed with
/// "Connection error.".
fn working_after_a_failed_request() -> (Kit, u64) {
    let (mut kit, card) = working();
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: message_entry(
            "a1",
            json!({ "role": "assistant", "content": [], "stopReason": "error",
                    "errorMessage": "Connection error." }),
        ),
    });
    (kit, card)
}

fn fails(kit: &mut Kit, card: u64, text: &str) -> Vec<View> {
    kit.settle(
        card,
        Ending::Failed {
            text: text.to_owned(),
        },
        0,
    )
}

fn status_of(kit: &mut Kit, card: u64) -> Status {
    match kit.show(ViewRef::Status).into_iter().next() {
        Some(View::Status(view)) => view
            .cards
            .into_iter()
            .find(|row| row.number == card)
            .map(|row| row.status)
            .expect("the card is on the status screen"),
        other => panic!("the status did not show: {other:?}"),
    }
}

fn session(kit: &Kit) -> Vec<Value> {
    kit.files
        .text(SESSION)
        .lines()
        .map(|line| serde_json::from_str(line).expect("a session line is JSON"))
        .collect()
}

fn fault_line(text: &str) -> LogLine {
    LogLine {
        writer: LineWriter::Fault,
        text: text.to_owned(),
    }
}

// ------------------------------------------------------ a run that failed

#[test]
fn a_run_that_failed_keeps_its_reason_on_the_card_and_the_status_screen() {
    let (mut kit, card) = working();
    let views = fails(&mut kit, card, "the provider said no");
    assert_eq!(views, vec![View::Changed]);
    assert_eq!(
        kit.faults(),
        vec![(Part::Run, Some(card), String::from("the provider said no"))]
    );
    assert_eq!(kit.card(card).log, vec![fault_line("the provider said no")]);
    assert_eq!(status_of(&mut kit, card), Status::Failed);
}

#[test]
fn a_fault_carries_the_clocks_time_as_rfc_3339() {
    let (mut kit, card) = working();
    fails(&mut kit, card, "the provider said no");
    assert_eq!(
        kit.core.take_faults(),
        vec![Fault {
            at: String::from("2026-11-21T12:00:00Z"),
            part: Part::Run,
            kind: FaultKind::Other,
            card: Some(card),
            text: Some(String::from("the provider said no")),
        }]
    );
}

#[test]
fn take_faults_gives_each_fault_once_oldest_first() {
    let mut kit = kit_up();
    ["one", "two"].into_iter().for_each(|text| {
        kit.host_says(FromHost::Fault {
            run: None,
            text: text.to_owned(),
        });
    });
    let texts: Vec<String> = kit
        .core
        .take_faults()
        .into_iter()
        .map(|fault| fault.text.unwrap_or_default())
        .collect();
    assert_eq!(texts, vec!["one", "two"]);
    assert!(kit.core.take_faults().is_empty());
    assert_eq!(
        kit.faults().len(),
        2,
        "taking them leaves them on the screen"
    );
}

#[test]
fn a_run_that_failed_with_no_words_has_no_text() {
    ["", "  \n "].into_iter().for_each(|text| {
        let (mut kit, card) = working();
        fails(&mut kit, card, text);
        assert_eq!(kit.faults(), vec![(Part::Run, Some(card), String::new())]);
    });
}

#[test]
fn a_faults_words_are_trimmed_and_cut_to_text_bytes() {
    let (mut kit, card) = working();
    fails(
        &mut kit,
        card,
        &format!("  {}  ", "x".repeat(LIMITS.text_bytes + 5)),
    );
    let faults = kit.faults();
    assert_eq!(faults[0].2, "x".repeat(LIMITS.text_bytes));
}

#[test]
fn a_fault_on_a_card_is_one_entry_at_the_end_of_its_session_in_pis_shape() {
    let (mut kit, card) = working();
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: json!({ "type": "session", "version": 3, "id": "the-session" }),
    });
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: user_entry("The task: do the work"),
    });
    fails(&mut kit, card, "the loop broke");
    assert_eq!(
        session(&kit).last(),
        Some(&json!({
            "type": "custom",
            "customType": "thread-flow-fault",
            "data": { "part": "run", "kind": "other", "text": "the loop broke" },
            "id": "f0000002",
            "parentId": "u1",
            "timestamp": "2026-11-21T12:00:00Z",
        }))
    );
}

#[test]
fn a_fault_on_a_session_with_no_message_hangs_on_nothing() {
    let (mut kit, card) = working();
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: json!({ "type": "session", "version": 3, "id": "the-session" }),
    });
    fails(&mut kit, card, "the model could not open");
    let last = session(&kit).pop().expect("the fault's entry");
    assert_eq!(last["parentId"], Value::Null);
    assert_eq!(last["id"], "f0000001");
}

#[test]
fn a_run_whose_last_request_failed_with_the_same_words_is_not_written_twice() {
    let (mut kit, card) = working_after_a_failed_request();
    fails(&mut kit, card, "Connection error.");
    assert_eq!(
        session(&kit).len(),
        1,
        "the request's error is there already"
    );
    assert_eq!(
        kit.card(card).log,
        vec![fault_line("the model request failed: Connection error.")]
    );
    assert_eq!(
        kit.faults(),
        vec![(Part::Run, Some(card), String::from("Connection error."))],
        "the status screen still has it"
    );
    assert_eq!(status_of(&mut kit, card), Status::Failed);
}

#[test]
fn a_run_that_failed_for_another_reason_than_its_last_request_is_written() {
    let (mut kit, card) = working_after_a_failed_request();
    fails(&mut kit, card, "the loop broke");
    assert_eq!(session(&kit).len(), 2);
}

#[test]
fn a_card_that_ran_well_after_a_failure_is_not_failed() {
    let (mut kit, card) = working();
    fails(&mut kit, card, "the provider said no");
    kit.files.put(
        SESSION,
        format!(
            "{}{}\n",
            kit.files.text(SESSION),
            assistant_entry("all done")
        )
        .as_bytes(),
    );
    assert_eq!(kit.card(card).state, StateName::Released);
    assert_eq!(status_of(&mut kit, card), Status::Stopped);
}

#[test]
fn a_released_card_whose_session_cannot_be_read_is_failed() {
    let (mut kit, card) = working();
    kit.settle(card, Ending::Stopped, 0);
    assert_eq!(status_of(&mut kit, card), Status::Stopped);
    kit.files.put(SESSION, b"{not json\n");
    assert_eq!(status_of(&mut kit, card), Status::Failed);
}

#[test]
fn a_run_that_was_stopped_is_no_fault() {
    let (mut kit, card) = working();
    let views = kit.settle(card, Ending::Stopped, 0);
    assert_eq!(views, vec![View::Changed]);
    assert!(kit.faults().is_empty());
    assert!(kit.core.take_faults().is_empty());
}

#[test]
fn a_run_that_ends_after_the_person_withdrew_says_its_end_was_not_written() {
    let (mut kit, card) = working();
    kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    let views = kit.settle(
        card,
        Ending::Done {
            text: String::from("too late"),
        },
        0,
    );
    assert_eq!(views, vec![View::Changed]);
    let faults = kit.faults();
    assert_eq!(faults.len(), 1);
    assert_eq!((faults[0].0, faults[0].1), (Part::Run, Some(card)));
    assert!(
        faults[0]
            .2
            .starts_with("the run's end was not written, since the card had moved on: "),
        "{}",
        faults[0].2
    );
}

#[test]
fn a_run_whose_end_the_store_will_not_take_is_a_fault_of_the_store() {
    let (mut kit, card) = working();
    kit.store.fail_appends_after(0);
    let views = kit.settle(
        card,
        Ending::Done {
            text: String::from("done"),
        },
        0,
    );
    assert_eq!(views.len(), 2);
    assert_eq!(views[0], View::Changed);
    assert!(matches!(&views[1], View::Failed(failed) if failed.error == ErrorKind::BrokenStore));
    let faults = kit.core.take_faults();
    assert_eq!(
        faults.len(),
        1,
        "a fault the store refuses says nothing more"
    );
    assert_eq!((faults[0].part, faults[0].card), (Part::Store, Some(card)));
    assert!(
        faults[0]
            .text
            .as_ref()
            .expect("text")
            .starts_with("the run's end could not be written: "),
        "{:?}",
        faults[0].text
    );
}

// ------------------------------------------------------------- the host

#[test]
fn a_fault_record_from_the_host_goes_on_its_runs_card() {
    let (mut kit, card) = working();
    let views = kit.host_says(FromHost::Fault {
        run: Some(run_id(card)),
        text: String::from("an unhandled rejection: boom"),
    });
    assert_eq!(views, vec![View::Changed]);
    assert_eq!(
        kit.faults(),
        vec![(
            Part::Host,
            Some(card),
            String::from("an unhandled rejection: boom")
        )]
    );
    assert_eq!(
        kit.card(card).log,
        vec![fault_line("an unhandled rejection: boom")]
    );
    assert_eq!(kit.card(card).run, RunState::Working, "the run goes on");
}

#[test]
fn a_fault_record_with_no_run_or_a_run_that_is_not_live_names_no_card() {
    let mut kit = kit_up();
    let mine = kit.new_card("mine", DoerChoice::Person, &[]);
    [
        (None, "one"),
        (Some(run_id(mine)), "two"),
        (Some(String::from("x")), "three"),
    ]
    .into_iter()
    .for_each(|(run, text)| {
        let views = kit.host_says(FromHost::Fault {
            run,
            text: text.to_owned(),
        });
        assert_eq!(views, vec![View::Changed]);
    });
    assert_eq!(
        kit.faults(),
        vec![
            (Part::Host, None, String::from("three")),
            (Part::Host, None, String::from("two")),
            (Part::Host, None, String::from("one")),
        ],
        "newest first"
    );
    assert!(kit.card(mine).log.is_empty(), "nothing is put on a card");
}

#[test]
fn a_ready_in_the_cores_protocol_is_no_fault() {
    let mut kit = kit();
    kit.host_says(FromHost::Ready {
        versions: String::from("node"),
    });
    assert!(kit.core.take_faults().is_empty());
}

#[test]
fn a_host_that_takes_no_run_is_a_fault_on_the_card_it_was_for() {
    let mut kit = kit_up();
    kit.host.go_down();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    assert_eq!(
        kit.faults(),
        vec![(
            Part::Host,
            Some(card),
            String::from("the model host took no record: the host is not up")
        )]
    );
    assert_eq!(kit.card(card).run, RunState::HostDown);
}

#[test]
fn withdrawing_while_the_host_takes_no_stop_is_a_fault_and_the_host_goes_down() {
    let (mut kit, card) = working();
    kit.host.go_down();
    let views = kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    assert!(
        matches!(views.first(), Some(View::Card(view)) if view.state == StateName::Withdrawn),
        "the move stands"
    );
    assert_eq!(views.last(), Some(&View::Changed));
    assert_eq!(
        kit.faults(),
        vec![(
            Part::Host,
            Some(card),
            String::from("the model host took no record: the host is not up")
        )]
    );
    let other = kit.new_card("another", DoerChoice::Character, &[]);
    assert_eq!(kit.card(other).run, RunState::HostDown);
}

// ------------------------------------------------- the source, the audit

#[test]
fn a_scratch_area_that_will_not_delete_on_withdraw_is_a_fault_and_the_move_stands() {
    let permissions = Permissions::none().with(ActionKind::ChangeFile, Permission::Alone);
    let source = FakeSource::new(PathBuf::from(common::FOLDER));
    let mut kit = kit_with_source(settings_with(permissions), Box::new(source.clone()));
    let card = kit.new_card("mine", DoerChoice::Person, &[]);
    source.held().lock().expect("the lock").broken = true;
    let views = kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    assert!(
        matches!(views.first(), Some(View::Card(view)) if view.state == StateName::Withdrawn),
        "{views:?}"
    );
    let faults = kit.faults();
    assert_eq!(faults.len(), 1);
    assert_eq!((faults[0].0, faults[0].1), (Part::Source, Some(card)));
    assert!(
        faults[0]
            .2
            .starts_with("the scratch area could not be deleted: "),
        "{}",
        faults[0].2
    );
}

#[test]
fn a_withdraw_whose_scratch_area_deletes_is_no_fault() {
    let mut kit = kit_up();
    let card = kit.new_card("mine", DoerChoice::Person, &[]);
    kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    assert!(kit.faults().is_empty());
}

#[test]
fn a_check_that_cannot_be_recorded_is_a_fault_of_the_audit_file() {
    let permissions = Permissions::none().with(ActionKind::ChangeFile, Permission::Alone);
    let mut kit = kit_with(settings_with(permissions));
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    kit.device.refuse_every(Op::Append);
    kit.permit(card, "read", json!({ "path": "a.txt" }));
    let faults = kit.core.take_faults();
    assert_eq!(
        faults.iter().map(|f| (f.part, f.card)).collect::<Vec<_>>(),
        vec![(Part::Session, Some(card)), (Part::Audit, Some(card))],
        "the fault that could not reach the session, then the audit's own"
    );
    assert!(
        faults[1]
            .text
            .as_ref()
            .expect("text")
            .starts_with("the check could not be recorded: "),
        "{:?}",
        faults[1].text
    );
}

// ------------------------------------------------------ the faults kept

#[test]
fn a_fault_that_comes_back_is_kept_once_and_is_news_once() {
    let mut kit = kit_up();
    (0..3).for_each(|_| {
        kit.host_says(FromHost::Fault {
            run: None,
            text: String::from("boom"),
        });
    });
    assert_eq!(kit.core.take_faults().len(), 1);
    assert_eq!(kit.faults().len(), 1);
}

#[test]
fn a_fault_with_other_words_another_part_or_another_card_is_another_fault() {
    let (mut kit, card) = working();
    kit.host_says(FromHost::Fault {
        run: None,
        text: String::from("boom"),
    });
    kit.host_says(FromHost::Fault {
        run: Some(run_id(card)),
        text: String::from("boom"),
    });
    fails(&mut kit, card, "boom");
    kit.host_says(FromHost::Fault {
        run: None,
        text: String::from("bang"),
    });
    assert_eq!(
        kit.faults(),
        vec![
            (Part::Host, None, String::from("bang")),
            (Part::Run, Some(card), String::from("boom")),
            (Part::Host, Some(card), String::from("boom")),
            (Part::Host, None, String::from("boom")),
        ]
    );
}

#[test]
fn the_core_keeps_limits_faults_and_forgets_the_oldest_after_that() {
    let mut kit = kit_up();
    (0..=LIMITS.faults).for_each(|n| {
        kit.host_says(FromHost::Fault {
            run: None,
            text: format!("fault {n}"),
        });
    });
    let faults = kit.faults();
    assert_eq!(faults.len(), LIMITS.faults);
    assert_eq!(faults[0].2, format!("fault {}", LIMITS.faults));
    assert_eq!(faults[LIMITS.faults - 1].2, "fault 1");
    assert_eq!(LIMITS.faults, 32);
}

#[test]
fn an_event_with_no_new_fault_adds_no_changed_view() {
    let mut kit = kit_up();
    let views = kit.show(ViewRef::Help);
    assert!(matches!(views.as_slice(), [View::Help(_)]), "{views:?}");
}

#[test]
fn a_session_that_cannot_be_read_at_the_start_is_a_fault_of_the_run() {
    let mut kit = kit_up();
    kit.files.put(SESSION, b"{\"type\":\"message\"\n");
    kit.new_card("book the room", DoerChoice::Character, &[]);
    let faults = kit.core.take_faults();
    assert_eq!(
        faults.iter().map(|f| (f.part, f.card)).collect::<Vec<_>>(),
        vec![(Part::Session, Some(0)), (Part::Run, Some(0))]
    );
    assert!(
        faults[1]
            .text
            .as_ref()
            .expect("text")
            .starts_with("the session of card 0:"),
        "{:?}",
        faults[1].text
    );
}

#[test]
fn a_store_that_cannot_be_read_by_the_outer_loop_is_a_fault_of_the_store() {
    let mut kit = kit_up();
    kit.store.fail_reads(true);
    kit.show(ViewRef::List);
    let faults = kit.core.take_faults();
    assert_eq!(faults.len(), 1);
    assert_eq!((faults[0].part, faults[0].card), (Part::Store, None));
}
