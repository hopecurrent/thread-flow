// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]
//! Knowledge bases as resources (`specs/10-knowledge.md`, `KB-*`): the body,
//! its validation, and the registry.

mod common;

use common::{Scratch, at};
use std::fs;
use thread_flow_domain::resource::{Kind, Source};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Location;
use thread_flow_ports::Store;
use thread_flow_ports::knowledge::{IndexCondition, IndexKind};
use thread_flow_service::resources::{Folder, Knowledge, MergePolicy, Registry};
use thread_flow_testkit::knowledge::base;

fn folder(scratch: &Scratch, id: &str) -> Folder {
    let root = scratch.join(id);
    fs::create_dir_all(&root).expect("the folder");
    let places = scratch.join(&format!("{id}-places"));
    fs::create_dir_all(&places).expect("the place root");
    Folder {
        id: id.to_owned(),
        name: id.to_owned(),
        location: Location::local(&root),
        remote: None,
        branch: String::from("main"),
        gate: vec![String::from("true")],
        place_root: Some(Location::local(&places)),
        scripts: Vec::new(),
        patience: std::time::Duration::from_secs(86_400),
        merge: MergePolicy::Person,
        source: Source::User,
    }
}

fn registry(test: &str) -> (Scratch, MemoryStore, Registry) {
    let scratch = Scratch::new(test);
    let code = folder(&scratch, "code");
    let docs = folder(&scratch, "docs");
    let mut store = MemoryStore::new();
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    registry.add_folder(&mut store, code, at()).expect("code");
    registry.add_folder(&mut store, docs, at()).expect("docs");
    (scratch, store, registry)
}

/// A knowledge base is a resource row of the kind `knowledge` (`KB-store`).
#[test]
fn kb_kind_a_knowledge_base_is_a_resource_kind() {
    assert_eq!(Kind::named("knowledge"), Ok(Kind::Knowledge));
    assert_eq!(Kind::Knowledge.word(), "knowledge");
}

#[test]
fn kb_body_a_lexical_base_covers_two_folders() {
    let knowledge = Knowledge::lexical("reference", "Reference", ["code", "docs"]).expect("a base");
    assert_eq!(knowledge.index, IndexKind::Lexical);
    assert!(knowledge.covers("code"));
    assert!(knowledge.covers("docs"));
    assert!(!knowledge.covers("notes"));
    assert_eq!(knowledge.indexed_rev("code"), None);
    assert_eq!(knowledge.chunk_lines, 80);
    assert_eq!(knowledge.chunk_bytes, 8_000);
    assert!(knowledge.deny.iter().any(|one| one == "*.pem"));
}

#[test]
fn kb_body_json_round_trips() {
    let (_scratch, _store, registry) = registry("json");
    let knowledge = base("reference", &["code", "docs"]);
    assert_eq!(
        Knowledge::from_json(&knowledge.to_json().expect("json")),
        Ok(knowledge)
    );
    assert_eq!(registry.folders().len(), 2);
}

#[test]
fn kb_body_reads_a_folder_by_name_and_a_nested_chunk() {
    let text = r#"{
        "id": "reference",
        "name": "Reference",
        "folders": ["code", {"id": "docs", "rev": "abc"}],
        "index": "lexical",
        "ignore": ["target"],
        "deny": ["*.pem"],
        "chunk_lines": 2,
        "chunk_bytes": 40
    }"#;
    let knowledge = Knowledge::from_json(text).expect("a base");
    assert_eq!(knowledge.folders[0].folder, "code");
    assert_eq!(knowledge.folders[1].folder, "docs");
    assert_eq!(knowledge.folders[1].rev, "abc");
    assert_eq!(knowledge.chunk_lines, 2);
    assert_eq!(knowledge.chunk_bytes, 40);
    assert_eq!(knowledge.source, Source::User);
}

#[test]
fn kb_validate_refuses_a_base_with_no_folder() {
    let mut knowledge = base("reference", &["code"]);
    knowledge.folders.clear();
    assert!(knowledge.check().is_err());
}

#[test]
fn kb_validate_refuses_one_folder_twice() {
    let knowledge = base("reference", &["code", "code"]);
    assert!(knowledge.check().is_err());
}

#[test]
fn kb_validate_refuses_a_folder_that_is_not_an_id() {
    let knowledge = base("reference", &["../code"]);
    assert!(knowledge.check().is_err());
}

#[test]
fn kb_validate_refuses_a_bad_pattern_and_bad_chunk_bounds() {
    let mut knowledge = base("reference", &["code"]);
    knowledge.deny = vec![String::from("[")];
    assert!(knowledge.check().is_err());
    knowledge = base("reference", &["code"]);
    knowledge.chunk_lines = 0;
    assert!(knowledge.check().is_err());
    knowledge = base("reference", &["code"]);
    knowledge.chunk_bytes = 0;
    assert!(knowledge.check().is_err());
}

#[test]
fn kb_body_states_are_computed_not_guessed() {
    assert_eq!(IndexCondition::named("fresh"), Ok(IndexCondition::Fresh));
    assert_eq!(IndexCondition::Stale.word(), "stale");
    assert_eq!(IndexKind::named("embedding"), Ok(IndexKind::Embedding));
    assert_eq!(IndexKind::Lexical.word(), "lexical");
}

/// Persistence keeps a knowledge base as a resource row of the kind `knowledge`
/// (`KB-store`).
#[test]
fn kb_add_registers_a_base_and_load_reads_it_back() {
    let (_scratch, mut store, mut registry) = registry("add");
    registry
        .add_knowledge(&mut store, base("reference", &["code", "docs"]), at())
        .expect("add");
    assert_eq!(registry.knowledge().len(), 1);
    assert_eq!(
        registry
            .knowledge_base("reference")
            .map(|one| one.name.as_str()),
        Some("reference")
    );
    let loaded = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    assert_eq!(loaded.knowledge(), registry.knowledge());
    assert_eq!(store.resources(Kind::Knowledge).expect("bases").len(), 1);
}

/// A base covers only a folder resource that exists, and the service refuses one that
/// names a folder it does not hold (`KB-cover`).
#[test]
fn kb_add_refuses_a_folder_that_is_not_registered() {
    let (_scratch, mut store, mut registry) = registry("missing-folder");
    let err = registry
        .add_knowledge(&mut store, base("reference", &["notes"]), at())
        .expect_err("no folder");
    assert!(err.contains("notes"));
    assert!(registry.knowledge().is_empty());
}

#[test]
fn kb_add_refuses_a_name_another_base_holds() {
    let (_scratch, mut store, mut registry) = registry("name");
    registry
        .add_knowledge(&mut store, base("reference", &["code"]), at())
        .expect("add");
    let mut other = base("other", &["docs"]);
    other.name = String::from("reference");
    assert!(registry.add_knowledge(&mut store, other, at()).is_err());
}

/// Changing a base changes the base and no folder (`KB-cover`).
#[test]
fn kb_update_and_remove_change_the_store_and_the_registry() {
    let (_scratch, mut store, mut registry) = registry("update");
    registry
        .add_knowledge(&mut store, base("reference", &["code"]), at())
        .expect("add");
    let mut changed = base("reference", &["code", "docs"]);
    changed.name = String::from("Reference");
    registry
        .update_knowledge(&mut store, changed.clone(), at())
        .expect("update");
    assert_eq!(registry.knowledge_base("reference"), Some(&changed));
    registry
        .remove_knowledge(&mut store, "reference")
        .expect("remove");
    assert!(registry.knowledge_base("reference").is_none());
    assert!(
        store
            .resource(Kind::Knowledge, "reference")
            .expect("store")
            .is_none()
    );
}

#[test]
fn kb_remove_of_a_missing_base_is_refused() {
    let (_scratch, mut store, mut registry) = registry("remove-missing");
    assert!(registry.remove_knowledge(&mut store, "reference").is_err());
}

/// The service refuses to remove a folder while a knowledge base covers it
/// (`KB-cover`).
#[test]
fn kb_folder_remove_refuses_a_folder_a_base_covers() {
    let (_scratch, mut store, mut registry) = registry("folder-covered");
    registry
        .add_knowledge(&mut store, base("reference", &["code"]), at())
        .expect("add");
    let err = registry
        .remove_folder(&mut store, "code")
        .expect_err("covered");
    assert!(err.contains("reference"));
    assert!(registry.folder("code").is_some());
}
