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

use common::{Kit, Scratch, at, settings_with};
use serde_json::json;
use std::fs;
use std::sync::{Arc, Mutex};
use thread_flow_domain::entry::Change;
use thread_flow_domain::resource::Source;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Folder as FolderPort;
use thread_flow_ports::Location;
use thread_flow_ports::host::{Outcome, ToHost};
use thread_flow_protocol::{ActionKind, DoerChoice, Permission, StateName, WaitName};
use thread_flow_service::resources::{Folder, MergePolicy, Registry};
use thread_flow_service::runs::{self, commit_message};

fn with_a_folder(test: &str) -> (Scratch, Kit) {
    let scratch = Scratch::new(test);
    let repo = scratch.join("repo");
    fs::create_dir_all(&repo).expect("the folder");
    let places = scratch.join("places");
    fs::create_dir_all(&places).expect("the place root");
    let folder = Folder::new(
        "repo",
        "Repo",
        Location::local(&repo),
        None,
        "main",
        vec![String::from("cargo"), String::from("test")],
        Some(Location::local(&places)),
        MergePolicy::Person,
        Source::User,
    )
    .expect("a folder");
    let mut store = MemoryStore::new();
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("a registry");
    registry
        .add_folder(&mut store, folder.clone(), at())
        .expect("the folder registers");
    let permissions = thread_flow_service::permissions::Permissions::none()
        .with(ActionKind::ChangeFile, Permission::Alone)
        .with(ActionKind::Publish, Permission::Propose);
    let mut settings = settings_with(permissions);
    settings.registry = Arc::new(Mutex::new(registry));
    let mut kit = common::kit_with(settings);
    kit.folders.register(&folder).expect("the fake folder");
    kit.ready();
    (scratch, kit)
}

fn the_card(kit: &mut Kit) -> u64 {
    kit.new_card("make the change", DoerChoice::Character, &[])
}

#[test]
fn run_forge_flow_a_code_run_works_in_the_cards_place() {
    let (scratch, mut kit) = with_a_folder("forge-place");
    let card = the_card(&mut kit);
    let cwd = match kit.run_record(card) {
        ToHost::Run { cwd, .. } => cwd,
        other => panic!("a run, not {other:?}"),
    };
    assert_eq!(
        cwd,
        scratch
            .join(&format!("places/{card}"))
            .display()
            .to_string()
    );
}

#[test]
fn run_forge_flow_a_finished_code_run_commits_pushes_and_waits_on_the_gate() {
    let (_scratch, mut kit) = with_a_folder("forge-end");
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
    let (_scratch, mut kit) = with_a_folder("forge-merge");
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
    let (_scratch, mut kit) = with_a_folder("forge-retry");
    let card = the_card(&mut kit);
    let first = kit.folders.open("repo", "main", card).expect("the place");
    let again = kit
        .folders
        .open("repo", "main", card)
        .expect("the place again");
    assert_eq!(first, again);
    assert_eq!(runs::branch(card), runs::branch(card));
}
