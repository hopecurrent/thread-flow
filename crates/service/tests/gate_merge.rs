// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The gate and the merge (`GATE-*`, `MERGE-*`): a code card's accept reads
//! one gate entry for the place's head, merges that sha once, and keeps the
//! folder and the place when the merge conflicts.

mod common;

use common::{Kit, code_card, folder_kit};
use thread_flow_domain::entry::Change;
use thread_flow_ports::Folder as FolderPort;
use thread_flow_ports::host::Outcome;
use thread_flow_protocol::{
    Action, ActionKind, DIFF_BYTES, ErrorKind, GateOutcome, Intent, StateName, View,
};
use thread_flow_service::runs;

fn gate(kit: &mut Kit, card: u64, code: i32, output: &str) {
    kit.ran(
        card,
        runs::gate_question(card),
        Outcome::Ran {
            code: Some(code),
            output: output.to_owned(),
        },
    );
}

fn accept(kit: &mut Kit, card: u64) -> Vec<View> {
    kit.intent(Intent::Move {
        card,
        action: Action::Accept,
    })
}

fn refusal(views: &[View]) -> &str {
    let [View::Failed(failed)] = views else {
        panic!("a failure, not {views:?}");
    };
    assert_eq!(failed.error, ErrorKind::Refused);
    &failed.text
}

#[test]
fn gate_run_a_code_run_starts_the_folders_gate_on_the_head_sha() {
    let (_scratch, mut kit) = folder_kit("gate-start", &["true"]);
    let (card, _head) = code_card(&mut kit);
    let started = kit.runner.started();
    let gate = started
        .iter()
        .find(|start| start.id == runs::gate_question(card))
        .expect("the gate started");
    assert_eq!(gate.words, vec![String::from("true")]);
    assert_eq!(gate.folder, _scratch.join(&format!("places/{card}")));
}

#[test]
fn gate_run_a_green_gate_is_an_entry_for_the_head_sha() {
    let (_scratch, mut kit) = folder_kit("gate-green-entry", &["true"]);
    let (card, head) = code_card(&mut kit);
    gate(&mut kit, card, 0, "all good");
    let view = kit.card(card);
    let gate = view.gate.expect("the card shows its gate");
    assert_eq!(gate.outcome, GateOutcome::Green);
    assert_eq!(gate.sha, head);
    assert_eq!(gate.log_tail, "all good");
    assert!(kit.store.changes().iter().any(|change| matches!(
        change,
        Change::Gate { card: about, sha, outcome, .. }
            if about.number() == card && sha == &head && outcome.is_green()
    )));
}

#[test]
fn gate_run_the_log_it_keeps_outside_the_folder_is_bounded() {
    let (_scratch, mut kit) = folder_kit("gate-log", &["true"]);
    let (card, _head) = code_card(&mut kit);
    gate(&mut kit, card, 0, &"x".repeat(10_000));
    let gate = kit.card(card).gate.expect("the gate");
    assert!(gate.log_tail.len() <= thread_flow_domain::entry::GATE_LOG_BYTES + 64);
    assert!(gate.log_tail.starts_with("(the start was left out)"));
}

#[test]
fn gate_fresh_a_red_gate_refuses_the_accept_and_names_the_sha() {
    let (_scratch, mut kit) = folder_kit("gate-red", &["true"]);
    let (card, head) = code_card(&mut kit);
    gate(&mut kit, card, 1, "a test failed");
    let views = accept(&mut kit, card);
    let text = refusal(&views);
    assert!(text.contains(&head), "{text}");
    assert!(text.contains("red"), "{text}");
    assert_eq!(kit.card(card).state, StateName::Promised);
    assert!(kit.folders.merged().is_empty());
}

#[test]
fn gate_fresh_an_absent_gate_refuses_the_accept_and_names_the_sha() {
    let (_scratch, mut kit) = folder_kit("gate-absent", &["true"]);
    let (card, head) = code_card(&mut kit);
    let views = accept(&mut kit, card);
    let text = refusal(&views);
    assert!(text.contains(&head), "{text}");
    assert!(text.contains("no entry"), "{text}");
    assert!(kit.folders.merged().is_empty());
}

#[test]
fn gate_fresh_a_green_gate_for_another_sha_is_refused() {
    let (_scratch, mut kit) = folder_kit("gate-stale", &["true"]);
    let (card, _head) = code_card(&mut kit);
    gate(&mut kit, card, 0, "all good");
    kit.folders.change("repo", card);
    let newer = kit
        .folders
        .commit("repo", card, "a newer change")
        .expect("a commit")
        .sha()
        .expect("a sha")
        .to_owned();
    let views = accept(&mut kit, card);
    let text = refusal(&views);
    assert!(text.contains(&newer), "{text}");
    assert!(text.contains("not the place's head"), "{text}");
    assert!(kit.folders.merged().is_empty());
}

/// A merge that lands advances the default branch, discards the card's place, and
/// keeps the merge as an entry the card's result names
/// (`MERGE-after`).
#[test]
fn merge_once_a_green_gate_and_the_accept_merge_one_sha() {
    let (_scratch, mut kit) = folder_kit("merge-once", &["true"]);
    let (card, head) = code_card(&mut kit);
    gate(&mut kit, card, 0, "all good");
    let views = accept(&mut kit, card);
    assert!(common::failure(&views).is_none(), "{views:?}");
    assert_eq!(kit.card(card).state, StateName::Accepted);
    assert_eq!(
        kit.folders.merged(),
        vec![(String::from("repo"), String::from("main"), head.clone())]
    );
    let view = kit.card(card);
    let merge = view.merge.expect("the card shows its merge");
    assert_eq!(merge.folder, "repo");
    assert_eq!(merge.branch, "main");
    assert_eq!(merge.sha, head);
    assert!(kit.folders.head("repo", card).is_err(), "the place is gone");
}

#[test]
fn merge_once_a_second_accept_changes_nothing() {
    let (_scratch, mut kit) = folder_kit("merge-second", &["true"]);
    let (card, _head) = code_card(&mut kit);
    gate(&mut kit, card, 0, "all good");
    accept(&mut kit, card);
    let before = kit.store.changes();
    let views = accept(&mut kit, card);
    assert!(common::failure(&views).is_some(), "{views:?}");
    assert_eq!(kit.store.changes(), before);
    assert_eq!(kit.folders.merged().len(), 1);
}

#[test]
fn merge_conflict_returns_the_card_to_promised_and_keeps_the_place() {
    let (_scratch, mut kit) = folder_kit("merge-conflict", &["true"]);
    let (card, head) = code_card(&mut kit);
    gate(&mut kit, card, 0, "all good");
    kit.folders.conflict(vec!["notes.txt".into()]);
    let views = accept(&mut kit, card);
    let text = refusal(&views);
    assert!(text.contains("notes.txt"), "{text}");
    assert_eq!(kit.card(card).state, StateName::Promised);
    assert_eq!(
        kit.folders.head("repo", card).expect("the place stays").sha,
        head
    );
    assert!(kit.folders.merged().is_empty());
    assert!(
        !kit.store
            .changes()
            .iter()
            .any(|change| matches!(change, Change::Merge { .. }))
    );
}

#[test]
fn merge_once_a_merge_kind_has_no_default_row_and_no_tool_reaches_it() {
    let permissions = thread_flow_service::permissions::Permissions::for_a_new_character();
    assert_eq!(
        permissions.get(ActionKind::Merge),
        thread_flow_protocol::Permission::Never
    );
    assert_eq!(thread_flow_service::permissions::kind_of("merge"), None);
}

/// `RUN-change-shown`: the card's view holds its branch's change whole up to
/// the view's bound, and says when it was cut.
#[rstest::rstest]
#[case::at_the_bound(DIFF_BYTES, false)]
#[case::past_the_bound(DIFF_BYTES + 1, true)]
fn run_change_shown_the_view_holds_the_change_up_to_its_bound(
    #[case] bytes: usize,
    #[case] more: bool,
) {
    let (_scratch, mut kit) = folder_kit("change-shown", &["true"]);
    let (card, _head) = code_card(&mut kit);
    let text = "+".repeat(bytes);
    kit.folders.differs("repo", card, &text);

    let change = kit.card(card).change.expect("the change");

    assert_eq!((change.text.len(), change.more), (DIFF_BYTES, more));
}

/// `RUN-change-shown`: a card whose branch changes nothing shows none.
#[test]
fn run_change_shown_a_card_that_changes_nothing_shows_none() {
    let (_scratch, mut kit) = folder_kit("change-none", &["true"]);
    let (card, _head) = code_card(&mut kit);

    assert_eq!(kit.card(card).change, None);
}
