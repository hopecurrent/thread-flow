// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The outside reports a card's work as an event the core applies once
//! (`OUT-*`): a retry changes nothing, a stale sha is ignored with its
//! reason, a merge never accepts, and a restart applies no duplicate.

mod common;

use rstest::rstest;

use common::{Kit, code_card, folder_kit, reopened, settings};
use thread_flow_domain::assignment::{AssignmentLedger, AssignmentState};
use thread_flow_ports::Folder as _;
use thread_flow_ports::folder::{OutsideEvent, OutsideKind};
use thread_flow_protocol::{DoerChoice, StateName, WaitName, WaitView};
use thread_flow_service::core::Event;

fn event(folder: &str, id: &str, kind: OutsideKind) -> Event {
    Event::Outside(OutsideEvent::new(folder, id, kind))
}

fn text(words: &str) -> String {
    words.to_owned()
}

fn wait_of(kit: &mut Kit, card: u64) -> Option<WaitView> {
    kit.card(card).wait
}

fn assignment_state(kit: &Kit, card: u64) -> Option<AssignmentState> {
    let entries = kit.store.appended();
    let ledger = AssignmentLedger::replay(&entries).expect("the ledger");
    ledger
        .assignment(thread_flow_domain::graph::TaskId::numbered(card))
        .map(thread_flow_domain::assignment::Assignment::state)
}

#[test]
fn out_once_the_same_gate_pass_moves_the_card_once() {
    let (_scratch, mut kit) = folder_kit("out-once", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    let passed = || {
        event(
            "repo",
            "gate-1",
            OutsideKind::GatePassed {
                sha: sha.clone(),
                entry: String::from("ok"),
            },
        )
    };
    kit.core.handle(passed());
    assert_eq!(kit.card(card).state, StateName::ReportedDone);
    assert_eq!(wait_of(&mut kit, card), None);
    let before = kit.store.appended().len();
    kit.core.handle(passed());
    assert_eq!(kit.store.appended().len(), before);
    assert_eq!(kit.card(card).state, StateName::ReportedDone);
}

#[test]
fn out_stale_a_push_of_another_sha_is_recorded_and_ignored() {
    let (_scratch, mut kit) = folder_kit("out-stale", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    kit.core.handle(event(
        "repo",
        "push-stale",
        OutsideKind::Pushed {
            branch: thread_flow_service::runs::branch(card),
            sha: format!("{sha}-other"),
        },
    ));
    let view = kit.card(card);
    assert_eq!(view.state, StateName::Promised);
    assert_eq!(view.wait.expect("the gate wait stays").on, WaitName::Work);
    let last = view.last_event.expect("the fact is visible");
    assert!(!last.applied);
    assert!(last.reason.expect("the reason").contains("sha"));
}

#[test]
fn out_wake_a_gate_pass_waits_on_a_person_for_a_review_routine() {
    let (_scratch, mut kit) = folder_kit("out-review", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    // A review routine's card names its routine; the gate pass waits on the
    // reviewer the routine names.
    let id = thread_flow_domain::graph::TaskId::numbered(card);
    let practice = thread_flow_domain::practice::PracticeRef {
        practice: String::from("forge"),
        version: 1,
        routine: String::from("review"),
    };
    let mut board = thread_flow_service::cards::load(&kit.store).expect("the board");
    thread_flow_service::cards::write(
        &mut kit.store,
        &mut board.graph,
        thread_flow_domain::entry::Writer::Person,
        std::time::SystemTime::now(),
        thread_flow_domain::entry::Change::Practice { task: id, practice },
    )
    .expect("the routine");
    kit.core.handle(event(
        "repo",
        "gate-review",
        OutsideKind::GatePassed {
            sha,
            entry: String::from("ok"),
        },
    ));
    let view = kit.card(card);
    assert_eq!(view.wait.expect("the review wait").on, WaitName::Person);
    assert_eq!(view.state, StateName::Promised);
}

#[test]
fn out_fail_a_gate_failure_runs_the_doer_and_keeps_a_bounded_log() {
    let (_scratch, mut kit) = folder_kit("out-fail", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    kit.core.handle(event(
        "repo",
        "gate-fail",
        OutsideKind::GateFailed {
            sha,
            log_tail: "x".repeat(thread_flow_domain::entry::GATE_LOG_BYTES + 100),
        },
    ));
    assert_eq!(assignment_state(&kit, card), Some(AssignmentState::Running));
    let gate = kit.card(card).gate.expect("the gate result");
    assert!(gate.log_tail.len() <= thread_flow_domain::entry::GATE_LOG_BYTES + 64);
}

#[test]
fn out_merge_a_merge_is_a_fact_and_never_an_accept() {
    let (_scratch, mut kit) = folder_kit("out-merge", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    kit.core.handle(event(
        "repo",
        "merge-1",
        OutsideKind::Merged {
            branch: thread_flow_service::runs::branch(card),
            sha: sha.clone(),
        },
    ));
    let view = kit.card(card);
    assert_ne!(view.state, StateName::Accepted);
    assert_eq!(view.state, StateName::Promised);
    assert_eq!(view.merge.expect("the merge fact").sha, sha);
}

#[test]
fn out_closed_the_wait_ends_failed_with_the_reason() {
    let (_scratch, mut kit) = folder_kit("out-closed", &["cargo", "test"]);
    let (card, _sha) = code_card(&mut kit);
    kit.core.handle(event(
        "repo",
        "closed-1",
        OutsideKind::Closed {
            branch: thread_flow_service::runs::branch(card),
            why: String::from("the branch was dropped"),
        },
    ));
    assert_eq!(assignment_state(&kit, card), Some(AssignmentState::Failed));
    let last = kit.card(card).last_event.expect("the fact is visible");
    assert!(last.applied);
}

#[test]
fn out_restart_a_poller_applies_no_duplicate() {
    let (_scratch, mut kit) = folder_kit("out-restart", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    let passed = event(
        "repo",
        "gate-1",
        OutsideKind::GatePassed {
            sha: sha.clone(),
            entry: String::from("ok"),
        },
    );
    kit.core.handle(passed.clone());
    let before = kit.card(card);
    let mut again = reopened(settings(), &kit);
    let entries = again.store.appended().len();
    again.core.handle(passed);
    assert_eq!(
        again.store.appended().len(),
        entries,
        "the duplicate writes nothing"
    );
    assert_eq!(again.card(card).last_event, before.last_event);
}

#[test]
fn out_cursor_a_poll_that_finds_nothing_writes_nothing_and_a_restart_reads_no_duplicate() {
    let (_scratch, mut kit) = folder_kit("out-cursor", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    assert!(kit.core.poll_outside().is_empty(), "the folder starts now");
    kit.folders.outside(OutsideEvent::new(
        "repo",
        "push-1",
        OutsideKind::Pushed {
            branch: thread_flow_service::runs::branch(card),
            sha,
        },
    ));
    let events = kit.core.poll_outside();
    assert_eq!(events.len(), 1);
    let before = kit.store.requests().len();
    assert!(kit.core.poll_outside().is_empty());
    assert_eq!(kit.store.requests().len(), before);
    let again = reopened(settings(), &kit);
    let mut again = again;
    assert!(again.core.poll_outside().is_empty());
}

#[test]
fn out_view_a_card_shows_the_last_event_it_saw() {
    let (_scratch, mut kit) = folder_kit("out-view", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    kit.core.handle(event(
        "repo",
        "gate-view",
        OutsideKind::GatePassed {
            sha,
            entry: String::from("ok"),
        },
    ));
    let view = kit.card(card);
    let last = view.last_event.as_ref().expect("the last event");
    assert_eq!(last.id, "gate-view");
    assert_eq!(last.kind, "gate-passed");
    assert!(last.applied);
    assert_eq!(view.event.as_ref(), view.last_event.as_ref());
    assert_eq!(
        view.gate.expect("the gate").outcome,
        thread_flow_protocol::GateOutcome::Green
    );
}

/// `OUT-card`: a fact that names no card is about none: it changes nothing,
/// is not kept, and shows on no card, though one card waits in its folder.
#[rstest]
#[case::another_branch(OutsideKind::Pushed { branch: text("main"), sha: text("abc") })]
#[case::no_such_card(OutsideKind::Closed { branch: text("card-99"), why: text("dropped") })]
#[case::not_a_cards_branch(OutsideKind::Closed { branch: text("card-00"), why: text("dropped") })]
#[case::an_unknown_sha(OutsideKind::GatePassed { sha: text("abc"), entry: text("ok") })]
fn out_card_a_fact_that_names_no_card_is_about_none(#[case] kind: OutsideKind) {
    let (_scratch, mut kit) = folder_kit("out-no-card", &["cargo", "test"]);
    let (card, _sha) = code_card(&mut kit);
    let before = kit.store.changes();
    kit.core.handle(event("repo", "fact-1", kind));
    assert_eq!(kit.store.changes(), before);
    assert_eq!(kit.card(card).last_event, None);
}

/// `OUT-card`: a sha two cards stand on names neither.
#[test]
fn out_card_a_sha_two_cards_stand_on_names_neither() {
    let (_scratch, mut kit) = folder_kit("out-two-cards", &["cargo", "test"]);
    let first = kit.new_card("one", DoerChoice::Character, &[]);
    let second = kit.new_card("two", DoerChoice::Character, &[]);
    let head = |card| kit.folders.head("repo", card).expect("a place").sha;
    let sha = head(first);
    assert_eq!(sha, head(second));
    let passed = OutsideKind::GatePassed {
        sha,
        entry: text("ok"),
    };
    kit.core.handle(event("repo", "gate-1", passed));
    assert_eq!(kit.card(first).last_event, None);
    assert_eq!(kit.card(second).last_event, None);
}

/// `OUT-stale`: a merge of an older commit of the card's branch is kept as
/// seen, and makes no merge entry.
#[test]
fn out_stale_a_merge_of_another_sha_is_no_merge_of_the_card() {
    let (_scratch, mut kit) = folder_kit("out-stale-merge", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    let merged = OutsideKind::Merged {
        branch: thread_flow_service::runs::branch(card),
        sha: format!("{sha}-older"),
    };
    kit.core.handle(event("repo", "merge-1", merged));
    let view = kit.card(card);
    assert_eq!(view.merge, None);
    assert!(!view.last_event.expect("the fact is visible").applied);
}
