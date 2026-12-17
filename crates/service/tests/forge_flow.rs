// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The forge flow (`RUN-forge-flow`, `RUN-branch`): a run works in the card's
//! place, ends on one branch and one commit, and waits on the gate instead of
//! reporting the card done.

mod common;

use common::{Kit, folder_kit};
use serde_json::json;
use thread_flow_domain::entry::Change;
use thread_flow_ports::Folder as FolderPort;
use thread_flow_ports::host::{Outcome, ToHost};
use thread_flow_protocol::{DoerChoice, StateName, WaitName};
use thread_flow_service::runs::{self, commit_message};

fn the_card(kit: &mut Kit) -> u64 {
    kit.new_card("make the change", DoerChoice::Character, &[])
}

/// A character works and commits in the card's place, never inside the folder's own
/// checkout (`FOLD-write`).
#[test]
fn run_forge_flow_a_code_run_works_in_the_cards_place() {
    let (scratch, mut kit) = folder_kit("forge-place", &["cargo", "test"]);
    let card = the_card(&mut kit);
    let cwd = match kit.run_record(card) {
        ToHost::Run { cwd, .. } => cwd,
        other => panic!("a run, not {other:?}"),
    };
    assert_eq!(
        cwd,
        scratch
            .join("places")
            .join(card.to_string())
            .display()
            .to_string()
    );
}

#[test]
fn run_forge_flow_a_finished_code_run_commits_pushes_and_waits_on_the_gate() {
    let (_scratch, mut kit) = folder_kit("forge-end", &["cargo", "test"]);
    let card = the_card(&mut kit);
    kit.folders.change("repo", card);
    kit.settle_done(card, "I changed it");
    let pushed = kit.folders.pushed();
    assert_eq!(pushed.len(), 1, "{pushed:?}");
    assert_eq!(pushed[0].2, runs::branch(card));
    let view = kit.card(card);
    assert_ne!(view.state, StateName::ReportedDone);
    assert_eq!(view.branch.as_deref(), Some(runs::branch(card).as_str()));
    assert_eq!(view.head.as_deref(), Some(pushed[0].3.as_str()));
    let wait = view.wait.expect("the card waits");
    assert_eq!(wait.on, WaitName::Work);
    assert_eq!(wait.what, "cargo test");
    assert!(
        kit.store
            .changes()
            .iter()
            .any(|change| matches!(change, Change::Wait { .. }))
    );
    assert!(
        !kit.store
            .changes()
            .iter()
            .any(|change| matches!(change, Change::ReportDone { .. }))
    );
}

/// A wait's name holds at most 200 bytes (`ASG-wait`), and a gate's command
/// line may hold more.
#[test]
fn run_forge_flow_a_code_run_waits_on_a_gate_however_long_its_command_line() {
    let line = format!("cargo test # {}", "é".repeat(150));
    let (_scratch, mut kit) = folder_kit("forge-long-gate", &["sh", "-c", &line]);
    let card = the_card(&mut kit);
    kit.folders.change("repo", card);
    kit.settle_done(card, "I changed it");
    let wait = kit.card(card).wait.expect("the card waits");
    assert!(
        wait.what.starts_with("sh -c cargo test # éé"),
        "{}",
        wait.what
    );
}

#[test]
fn run_branch_a_branch_is_named_from_the_card_and_never_from_a_model() {
    assert_eq!(runs::branch(7), "card-7");
    assert_eq!(runs::branch_name(7), "card-7");
    assert_eq!(runs::branch_for(7), "card-7");
    let message = commit_message(7, "make the change", "card-7");
    assert!(message.contains("card 7"));
    assert!(message.contains("make the change"));
    assert!(message.contains("Thread-Flow-Card: 7"));
    assert!(message.contains("Thread-Flow-Run: card-7"));
}

#[test]
fn run_forge_flow_a_model_asking_to_merge_is_refused_for_a_missing_tool() {
    let (_scratch, mut kit) = folder_kit("forge-merge", &["cargo", "test"]);
    let card = the_card(&mut kit);
    let outcome = kit.permit(card, "merge", json!({}));
    assert!(
        matches!(&outcome, Outcome::Refused { reason } if reason.contains("no such tool")),
        "{outcome:?}"
    );
    let outcome = kit.permit(card, "push", json!({ "branch": "main" }));
    assert!(
        matches!(&outcome, Outcome::Refused { reason } if reason.contains("no such tool")),
        "{outcome:?}"
    );
    assert!(kit.folders.pushed().is_empty());
}

#[test]
fn run_forge_flow_a_retry_finds_the_same_place_and_the_same_branch() {
    let (_scratch, mut kit) = folder_kit("forge-retry", &["cargo", "test"]);
    let card = the_card(&mut kit);
    let first = kit.folders.open("repo", "main", card).expect("the place");
    let again = kit
        .folders
        .open("repo", "main", card)
        .expect("the place again");
    assert_eq!(first, again);
    assert_eq!(runs::branch(card), runs::branch(card));
}
