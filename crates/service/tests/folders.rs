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
//! Folders as resources (`specs/06-resources.md`, `FOLD-*`): the body, its
//! validation, the registry, and removal while a card still names one.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thread_flow_domain::resource::{Kind, Source};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Location;
use thread_flow_ports::Store;
use thread_flow_service::resources::{Folder, MergePolicy, Registry};

fn at() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_795_262_400)
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Scratch {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.subsec_nanos());
        let root = std::env::temp_dir().join(format!(
            "thread-flow-folder-{test}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("the scratch folder");
        Scratch(root)
    }

    fn join(&self, rest: &str) -> PathBuf {
        self.0.join(rest)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn body(test: &str) -> (Scratch, Folder) {
    let scratch = Scratch::new(test);
    let repo = scratch.join("repo");
    fs::create_dir_all(&repo).expect("the folder");
    let places = scratch.join("places");
    fs::create_dir_all(&places).expect("the place root");
    let folder = Folder {
        id: String::from("repo"),
        name: String::from("Repo"),
        location: Location::local(&repo),
        remote: None,
        branch: String::from("main"),
        gate: vec![String::from("true")],
        place_root: Some(Location::local(&places)),
        merge: MergePolicy::Person,
        source: Source::User,
    };
    (scratch, folder)
}

fn second(scratch: &Scratch, first: &Folder) -> Folder {
    let root = scratch.join("repo-two");
    fs::create_dir_all(&root).expect("the second folder");
    Folder {
        id: String::from("repo-two"),
        name: String::from("Repo Two"),
        location: Location::local(&root),
        ..first.clone()
    }
}

fn store_with(folder: &Folder) -> MemoryStore {
    let mut store = MemoryStore::new();
    let resource = thread_flow_domain::resource::Resource::new(
        Kind::Folder,
        &folder.id,
        &folder.name,
        Source::User,
        folder.to_json().expect("json").into_bytes(),
        at(),
    )
    .expect("a resource");
    store.keep_resource(&resource).expect("kept");
    store
}

#[test]
fn fold_kind_a_folder_is_a_resource_kind() {
    assert_eq!(Kind::named("folder"), Ok(Kind::Folder));
    assert_eq!(Kind::Folder.word(), "folder");
}

#[test]
fn fold_validate_refuses_a_location_that_is_not_there() {
    let (_scratch, mut folder) = body("validate-location");
    folder.location = Location::local("/not/a/folder/thread-flow");
    assert!(folder.check().is_err());
}

fn two(test: &str) -> (Scratch, Folder, MemoryStore, Registry) {
    let (scratch, first) = body(test);
    let second = second(&scratch, &first);
    let mut store = store_with(&first);
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    registry.add_folder(&mut store, second, at()).expect("add");
    (scratch, first, store, registry)
}

#[test]
fn fold_validate_refuses_a_bad_default_branch() {
    let (_scratch, mut folder) = body("validate-branch");
    folder.branch = String::new();
    assert!(folder.check().is_err());
    folder.branch = "x".repeat(255);
    assert!(folder.check().is_ok());
    folder.branch = "x".repeat(256);
    assert!(folder.check().is_err());
    folder.branch = String::from("ma\nin");
    assert!(folder.check().is_err());
}

#[test]
fn fold_validate_refuses_a_remote_with_no_branch() {
    let (_scratch, mut folder) = body("validate-remote");
    folder.remote = Some(String::from("https://example.invalid/repo.git"));
    folder.branch = String::new();
    assert!(folder.check().is_err());
}

#[test]
fn fold_validate_refuses_a_bad_remote_and_accepts_a_good_one() {
    let (_scratch, mut folder) = body("validate-remote-words");
    folder.remote = Some(String::from("https://example.invalid/repo.git"));
    assert!(folder.check().is_ok());
    folder.remote = Some(String::new());
    assert!(folder.check().is_err());
    folder.remote = Some(String::from("https://example.invalid/a\nb"));
    assert!(folder.check().is_err());
}

#[test]
fn fold_body_answers_its_parts() {
    let (_scratch, mut folder) = body("parts");
    folder.merge = MergePolicy::Gate;
    let path = folder.location.path().expect("a path").to_path_buf();
    assert_eq!(&*folder, "repo");
    assert_eq!(<Folder as AsRef<str>>::as_ref(&folder), "repo");
    assert_eq!(folder.path(), Some(path.as_path()));
    assert_eq!(folder.merge_policy(), MergePolicy::Gate);
}

#[test]
fn fold_validate_refuses_gate_words_that_are_not_a_build_script() {
    let (_scratch, mut folder) = body("validate-gate");
    folder.gate = Vec::new();
    assert!(folder.check().is_err());
}

#[test]
fn fold_validate_refuses_a_place_root_inside_the_folder() {
    let (_scratch, mut folder) = body("validate-inside");
    let inside = folder.location.path().expect("a path").join("places");
    folder.place_root = Some(Location::local(inside));
    assert!(folder.check().is_err());
}

#[test]
fn fold_body_reads_a_plain_path_branch_and_gate_line() {
    let (scratch, _folder) = body("plain-json");
    let repo = scratch.join("repo");
    let places = scratch.join("places");
    let text = format!(
        r#"{{"id":"repo","name":"Repo","location":"{}","default_branch":"main","gate":"cargo test","place_root":"{}"}}"#,
        repo.display(),
        places.display()
    );
    let folder = Folder::from_json(&text).expect("a plain folder");
    assert_eq!(folder.branch, "main");
    assert_eq!(folder.gate, ["cargo", "test"]);
    assert_eq!(folder.default_branch(), "main");
    assert_eq!(folder.places(), Some(places.as_path()));
}

#[test]
fn fold_body_json_round_trips() {
    let (_scratch, folder) = body("json");
    assert_eq!(
        Folder::from_json(&folder.to_json().expect("json")),
        Ok(folder)
    );
}

#[test]
fn fold_body_two_folders_register_and_load() {
    let (scratch, first) = body("load");
    let second = second(&scratch, &first);
    let mut store = store_with(&first);
    let second_resource = thread_flow_domain::resource::Resource::new(
        Kind::Folder,
        &second.id,
        &second.name,
        Source::User,
        second.to_json().expect("json").into_bytes(),
        at(),
    )
    .expect("a resource");
    store.keep_resource(&second_resource).expect("kept");
    let registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    assert_eq!(registry.folders().len(), 2);
    assert_eq!(
        registry.folder("repo-two").map(|one| one.name.as_str()),
        Some("Repo Two")
    );
    assert_eq!(
        registry.folder_named("Repo Two").map(|one| one.id.as_str()),
        Some("repo-two")
    );
}

#[test]
fn fold_add_refuses_a_folder_that_does_not_fit() {
    let (_scratch, mut folder) = body("add-bad");
    folder.location = Location::local("/not/a/folder/thread-flow");
    let mut store = MemoryStore::new();
    let mut registry = Registry::default();
    assert!(registry.add_folder(&mut store, folder, at()).is_err());
    assert!(registry.folders().is_empty());
    assert!(store.resources(Kind::Folder).expect("folders").is_empty());
}

#[test]
fn fold_update_puts_the_new_body_in_place() {
    let (_scratch, first) = body("update");
    let mut store = store_with(&first);
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    let mut changed = first.clone();
    changed.gate = vec![String::from("cargo"), String::from("test")];
    registry
        .update_folder(&mut store, changed.clone(), at())
        .expect("update");
    assert_eq!(registry.folder("repo").expect("folder").gate, changed.gate);
    assert_eq!(
        store
            .resource(Kind::Folder, "repo")
            .expect("store")
            .expect("the resource")
            .body,
        changed.to_json().expect("json").into_bytes()
    );
}

#[test]
fn fold_update_refuses_a_name_another_folder_holds() {
    let (_scratch, first, mut store, mut registry) = two("update-name");
    let mut changed = first.clone();
    changed.name = String::from("Repo Two");
    assert!(registry.update_folder(&mut store, changed, at()).is_err());
}

#[test]
fn fold_remove_refuses_a_folder_a_card_still_names() {
    let (_scratch, first, mut store, mut registry) = two("remove-open");
    let err = registry
        .remove_folder_when_unused(&mut store, "repo", &[7])
        .expect_err("a card still names it");
    assert!(err.contains('7'));
    assert!(registry.folder("repo").is_some());
    let err = registry
        .update_folder(
            &mut store,
            {
                let mut named = first.clone();
                named.name = String::from("Repo Two");
                named
            },
            at(),
        )
        .expect_err("another folder has the name");
    assert!(err.contains("already taken"));
    assert_eq!(registry.folder("repo").expect("folder").name, "Repo");
}

#[test]
fn fold_remove_unused_removes_a_folder_and_refuses_a_missing_one() {
    let (_scratch, first) = body("remove-unused");
    let mut store = store_with(&first);
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    registry
        .remove_unused_folder(&mut store, "repo")
        .expect("remove");
    assert!(registry.folder("repo").is_none());
    assert!(registry.remove_unused_folder(&mut store, "repo").is_err());
}

#[test]
fn fold_remove_takes_a_folder_no_card_names() {
    let (_scratch, first) = body("remove");
    let mut store = store_with(&first);
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    registry.remove_folder(&mut store, "repo").expect("remove");
    assert!(registry.folder("repo").is_none());
    assert!(
        store
            .resource(Kind::Folder, "repo")
            .expect("store")
            .is_none()
    );
}
