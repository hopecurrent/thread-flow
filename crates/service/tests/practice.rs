// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails with a panic and an expect (ADR 0016)"
)]

//! A practice imports into a workspace, its routines expand into cards, and a
//! builtin practice stays read-only while its clone belongs to the person.

mod common;

use std::fs;
use std::time::{Duration, SystemTime};

use thread_flow_domain::practice::{Practice, PracticeRef, RequiredKind, RequiredResource};
use thread_flow_domain::resource::Source;
use thread_flow_domain::task::DoneWhen;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Location;
use thread_flow_ports::Store;
use thread_flow_service::cards;
use thread_flow_service::practice::{clone, forge, import, remove, update, use_routine};
use thread_flow_service::resources::{CharacterTemplate, Folder, MergePolicy, Registry};

fn at() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

fn templates() -> Vec<CharacterTemplate> {
    [
        include_str!("../../../templates/characters/auditor.toml"),
        include_str!("../../../templates/characters/coder.toml"),
    ]
    .into_iter()
    .map(|text| {
        let template: CharacterTemplate = toml::from_str(text).expect("a character template");
        template.check().expect("a valid character template");
        template
    })
    .collect()
}

fn registry(store: &mut MemoryStore, with_folder: bool, with_gate: bool) -> Registry {
    let mut registry = Registry::new(Vec::new(), templates());
    if with_folder {
        let scratch = common::Scratch::new("practice");
        let path = scratch.join("folder");
        fs::create_dir_all(&path).expect("the folder");
        let folder = Folder::new(
            "folder",
            "Folder",
            Location::local(path),
            None,
            "main",
            if with_gate {
                vec!["cargo".to_owned(), "test".to_owned()]
            } else {
                Vec::new()
            },
            None,
            MergePolicy::Person,
            Source::User,
        )
        .expect("a folder");
        registry
            .add_folder(store, folder, at())
            .expect("the folder in the registry");
    }
    registry
}

fn imported_forge() -> (MemoryStore, Practice) {
    let mut store = MemoryStore::new();
    let registry = registry(&mut store, true, true);
    let practice = import(
        &mut store,
        &registry,
        &forge().expect("forge"),
        "demo",
        at(),
    )
    .expect("the forge import");
    (store, practice)
}

/// The program ships `forge` version 1 as read-only data, with its routines,
/// templates, folder, and policy (`PRAC-forge`), and importing adds its definitions
/// to the workspace and no card (`PRAC-import`).
#[test]
fn forge_imports_into_a_workspace_with_a_folder() {
    let (store, imported) = imported_forge();
    assert_eq!(imported.id, "forge");
    assert_eq!(imported.name, "Forge");
    assert_eq!(imported.version, 1);
    assert_eq!(imported.source, Source::Builtin);
    assert_eq!(imported.workspace, "demo");
    assert!(!imported.goal.is_empty());
    assert_eq!(
        imported
            .routines
            .iter()
            .map(|routine| routine.id.as_str())
            .collect::<Vec<_>>(),
        ["intake", "design", "implement", "gate", "merge", "report"]
    );
    assert_eq!(
        imported
            .roles
            .iter()
            .map(|role| role.name.as_str())
            .collect::<Vec<_>>(),
        ["card maker", "doer", "explainer", "dealer"]
    );
    assert_eq!(
        imported
            .templates
            .iter()
            .map(|template| template.id.as_str())
            .collect::<Vec<_>>(),
        ["auditor", "coder"]
    );
    assert_eq!(imported.resources.len(), 1);
    assert_eq!(imported.resources[0].kind, RequiredKind::Folder);
    assert!(imported.resources[0].gate);
    assert_eq!(imported.policy[0].id, "merge-is-the-persons");
    assert_eq!(
        store.practice("demo", "forge").expect("the practice"),
        Some(imported)
    );
}

/// A card made by a routine records the practice's id, version, and the routine
/// (`PRAC-card`).
#[test]
fn intake_expands_into_a_card_with_its_mark() {
    let (mut store, practice) = imported_forge();
    let cards = use_routine(&mut store, &practice, "intake", at()).expect("the intake cards");
    assert_eq!(cards.len(), 1);
    let board = cards::load(&store).expect("the ledger");
    let task = board
        .graph
        .task(thread_flow_domain::graph::TaskId::numbered(0))
        .expect("the card");
    assert_eq!(task.done_when(), DoneWhen::LargerTask);
    assert_eq!(
        task.practice(),
        Some(&PracticeRef {
            practice: "forge".to_owned(),
            version: 1,
            routine: "intake".to_owned(),
        })
    );
    assert_eq!(task.needs(), &["the folder".to_owned()]);
    assert_eq!(
        task.doer(),
        &thread_flow_domain::task::Doer::Character {
            model: "auditor".to_owned()
        }
    );
}

#[test]
fn every_routine_mark_follows_its_approval() {
    let (mut store, practice) = imported_forge();
    let mut marks = Vec::new();
    for routine in ["intake", "design", "implement", "gate", "merge", "report"] {
        let cards = use_routine(&mut store, &practice, routine, at()).expect("the routine's cards");
        let board = cards::load(&store).expect("the ledger");
        let task = board
            .graph
            .task(thread_flow_domain::graph::TaskId::numbered(cards[0]))
            .expect("the card");
        marks.push((routine, task.done_when()));
    }
    assert_eq!(
        marks,
        [
            ("intake", DoneWhen::LargerTask),
            ("design", DoneWhen::Person),
            ("implement", DoneWhen::LargerTask),
            ("gate", DoneWhen::Check),
            ("merge", DoneWhen::Person),
            ("report", DoneWhen::LargerTask),
        ]
    );
}

/// A step's doer becomes the card's doer (`PRAC-doer`).
#[test]
fn design_carries_its_doer_evidence_and_needs() {
    let (mut store, practice) = imported_forge();
    let cards = use_routine(&mut store, &practice, "design", at()).expect("the design cards");
    let board = cards::load(&store).expect("the ledger");
    let task = board
        .graph
        .task(thread_flow_domain::graph::TaskId::numbered(cards[0]))
        .expect("the card");
    assert_eq!(task.done_when(), DoneWhen::Person);
    assert_eq!(
        task.doer(),
        &thread_flow_domain::task::Doer::Character {
            model: "auditor".to_owned()
        }
    );
    assert_eq!(task.brief(), "Cite: the design, the spec");
    assert_eq!(
        task.needs(),
        &["the request".to_owned(), "the folder".to_owned()]
    );
}

/// A missing required resource refuses the import and names it (`PRAC-import`).
#[test]
fn a_missing_folder_refuses_the_import() {
    let mut store = MemoryStore::new();
    let registry = registry(&mut store, false, false);
    let error = import(
        &mut store,
        &registry,
        &forge().expect("forge"),
        "demo",
        at(),
    )
    .expect_err("a missing folder");
    assert!(error.contains("a folder with a gate"), "{error}");
}

/// A missing required template refuses the import and names it (`PRAC-import`).
#[test]
fn a_missing_template_refuses_the_import() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(Vec::new(), Vec::new());
    registry
        .add_folder(
            &mut store,
            Folder::new(
                "folder",
                "Folder",
                Location::local(std::env::temp_dir()),
                None,
                "main",
                vec!["cargo".to_owned(), "test".to_owned()],
                None,
                MergePolicy::Person,
                Source::User,
            )
            .expect("a folder"),
            at(),
        )
        .expect("the folder in the registry");
    let error = import(
        &mut store,
        &registry,
        &forge().expect("forge"),
        "demo",
        at(),
    )
    .expect_err("a missing template");
    assert!(error.contains("auditor"), "{error}");
}

/// A missing required mailbox or budget refuses the import and names it
/// (`PRAC-import`).
#[test]
fn a_missing_mailbox_or_budget_refuses_the_import() {
    let mut store = MemoryStore::new();
    let registry = registry(&mut store, true, true);
    for (kind, words) in [
        (RequiredKind::Mailbox, "a mailbox"),
        (RequiredKind::Budget, "a budget"),
    ] {
        let mut practice = forge().expect("forge");
        practice.resources = vec![RequiredResource { kind, gate: false }];
        let error =
            import(&mut store, &registry, &practice, "demo", at()).expect_err("a missing resource");
        assert!(error.contains(words), "{error}");
    }
}

/// A builtin practice is read-only and cloneable, and a clone is a user practice that
/// keeps the version it came from (`PRAC-builtin`, `PRAC-version`).
#[test]
fn a_builtin_stays_read_only_and_its_clone_is_the_persons() {
    let (mut store, mut practice) = imported_forge();
    let error = practice
        .update("Other", at())
        .expect_err("a builtin is read-only");
    assert!(error.to_string().contains("read-only"), "{error}");
    let mut copy = clone(
        &mut store,
        &practice,
        "forge-copy",
        "Forge Copy",
        "demo",
        at(),
    )
    .expect("the clone");
    assert_eq!(copy.source, Source::User);
    assert_eq!(copy.version, 1);
    assert_eq!(copy.id, "forge-copy");
    assert_eq!(copy.name, "Forge Copy");
    assert_eq!(copy.workspace, "demo");
    update(
        &mut store,
        &mut copy,
        "Forge Copy 2",
        at() + Duration::from_secs(1),
    )
    .expect("the clone's update");
    assert_eq!(copy.name, "Forge Copy 2");
    let kept = store
        .practice("demo", "forge-copy")
        .expect("the practice")
        .expect("the clone");
    assert_eq!(kept.name, "Forge Copy 2");
}

/// Removing a practice removes its definitions and its row, and keeps a card already
/// made under it (`PRAC-remove`, `PRAC-remove-store`).
#[test]
fn removing_the_practice_keeps_its_cards() {
    let (mut store, practice) = imported_forge();
    use_routine(&mut store, &practice, "intake", at()).expect("the intake cards");
    let before = store.entries().expect("the entries").len();
    remove(&mut store, "demo", "forge").expect("the removal");
    assert_eq!(store.practice("demo", "forge").expect("the practice"), None);
    assert_eq!(store.entries().expect("the entries").len(), before);
    let board = cards::load(&store).expect("the ledger");
    assert!(
        board
            .graph
            .task(thread_flow_domain::graph::TaskId::numbered(0))
            .is_some()
    );
}

#[test]
fn an_unknown_routine_is_refused() {
    let (mut store, practice) = imported_forge();
    let error = use_routine(&mut store, &practice, "review", at()).expect_err("an unknown routine");
    assert!(error.contains("review"), "{error}");
}

/// A practice holds its own fields and no task, session, artifact, or entry
/// (`PRAC-model`).
#[test]
fn a_practice_carries_no_data() {
    let mut practice = forge().expect("forge");
    practice.routines.clear();
    let mut body = serde_json::to_value(&practice).expect("the practice as JSON");
    body["tasks"] = serde_json::Value::Array(Vec::new());
    let error = Practice::from_json(&serde_json::to_string(&body).expect("the JSON"))
        .expect_err("a data field");
    assert!(error.to_string().contains("unknown field"), "{error}");
}
