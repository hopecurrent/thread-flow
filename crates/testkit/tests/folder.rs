// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The folder seam's fake (`specs/06-resources.md`, `FOLD-tests`): every
//! call, every answer, and one trouble class for each refusal.

use std::path::PathBuf;
use std::sync::Arc;
use thread_flow_domain::resource::Source;
use thread_flow_ports::folder::{Committed, Folder, Location, Merge, OutsideEvent, OutsideKind};
use thread_flow_service::resources::{Folder as FolderBody, MergePolicy};
use thread_flow_testkit::folder::{FakeFolders, Trouble};
use thread_flow_testkit::folder_contract::a_merge_lands_on_the_branch_it_names;

fn body(id: &str, name: &str) -> FolderBody {
    FolderBody {
        id: id.to_owned(),
        name: name.to_owned(),
        location: Location::local("/repo"),
        remote: None,
        branch: String::from("main"),
        gate: vec![String::from("true")],
        place_root: Some(Location::local("/places")),
        merge: MergePolicy::Person,
        scripts: Vec::new(),
        patience: std::time::Duration::from_secs(86_400),
        source: Source::User,
    }
}

fn fake() -> FakeFolders {
    let mut folders = FakeFolders::new();
    folders
        .register_folder("repo", Location::local("/repo"), "main", "/places")
        .expect("a folder");
    folders
}

#[test]
fn the_fake_keeps_the_state_a_test_holds() {
    let folders = fake();
    assert!(Arc::ptr_eq(&folders.held(), &folders.held()));
}

#[test]
fn the_fake_registers_a_body_and_opens_its_place() {
    let mut folders = FakeFolders::new();
    folders.register(&body("repo", "Repo")).expect("register");
    let place = folders.open("repo", "main", 1).expect("open");
    assert_eq!(place.root, PathBuf::from("/places/1"));
    assert_eq!(place.branch, "main");
    assert_eq!(folders.head("repo", 1).expect("head").sha, "main");
}

#[test]
fn the_fake_registers_under_its_shorter_names() {
    let mut folders = FakeFolders::new();
    folders.add(&body("one", "One")).expect("add");
    folders
        .add_folder(
            "two",
            Location::local("/two"),
            "main",
            Some(PathBuf::from("/two-places")),
        )
        .expect("two");
    folders
        .register_folder("three", Location::local("/three"), "main", "/three-places")
        .expect("three");
    assert_eq!(folders.open("one", "main", 1).expect("one").branch, "main");
    assert_eq!(folders.open("two", "main", 2).expect("two").branch, "main");
    assert_eq!(
        folders.open("three", "main", 3).expect("three").branch,
        "main"
    );
}

#[test]
fn the_fake_commits_only_a_change_and_answers_nothing_else() {
    let mut folders = fake();
    folders.open("repo", "main", 1).expect("open");
    assert_eq!(
        folders.commit("repo", 1, "no work").expect("commit"),
        Committed::Nothing
    );
    folders.change("repo", 1);
    let made = folders.commit("repo", 1, "the work").expect("commit");
    assert_eq!(made.sha(), Some("sha-repo-1-0-the work"));
    assert_eq!(
        folders.head("repo", 1).expect("head").sha,
        "sha-repo-1-0-the work"
    );
}

#[test]
fn the_fake_refuses_the_default_branch_and_force() {
    let mut folders = fake();
    folders.open("repo", "main", 1).expect("open");
    let default = folders.push("repo", 1, "main", "abc");
    assert_eq!(
        default.expect_err("default").kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let empty = folders.push("repo", 1, "", "abc");
    assert_eq!(
        empty.expect_err("empty").kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let force = folders.push("repo", 1, "+work", "abc");
    assert_eq!(
        force.expect_err("force").kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let plus = folders.push("repo", 1, "work", "+abc");
    assert_eq!(
        plus.expect_err("force").kind(),
        std::io::ErrorKind::PermissionDenied
    );
}

#[test]
fn the_fake_records_a_push_and_answers_already_once() {
    let mut folders = fake();
    folders.open("repo", "main", 1).expect("open");
    folders.push("repo", 1, "work", "abc").expect("push");
    assert_eq!(
        folders.pushed(),
        vec![(
            String::from("repo"),
            1,
            String::from("work"),
            String::from("abc")
        )]
    );
    assert_eq!(
        folders.merge("repo", "main", "abc").expect("merge"),
        Merge::Done
    );
    assert_eq!(
        folders.merge("repo", "main", "abc").expect("again"),
        Merge::Already
    );
    assert_eq!(
        folders.merged(),
        vec![(
            String::from("repo"),
            String::from("main"),
            String::from("abc")
        )]
    );
}

#[test]
fn the_fake_answers_a_conflict_then_lands() {
    let mut folders = fake();
    folders.conflict(vec![PathBuf::from("a.txt")]);
    assert_eq!(
        folders.merge("repo", "main", "abc").expect("merge"),
        Merge::Conflict(vec![PathBuf::from("a.txt")])
    );
    assert_eq!(
        folders.merge("repo", "main", "abc").expect("merge"),
        Merge::Done
    );
}

#[test]
fn the_fake_forgets_a_place_and_keeps_the_card_rule() {
    let mut folders = fake();
    folders
        .register_folder("other", Location::local("/other"), "main", "/other-places")
        .expect("a folder");
    folders.open("repo", "main", 1).expect("open");
    folders.open("repo", "main", 2).expect("open");
    folders.forget("repo", 1).expect("forget");
    assert!(folders.head("repo", 1).is_err());
    folders
        .open("other", "main", 1)
        .expect("the first card is free");
    assert!(folders.open("other", "main", 2).is_err());
}

#[test]
fn the_fake_refuses_a_second_folder_for_one_card() {
    let mut folders = fake();
    folders
        .register_folder("other", Location::local("/other"), "main", "/other-places")
        .expect("a folder");
    folders.open("repo", "main", 1).expect("open");
    let err = folders.open("other", "main", 1).expect_err("one folder");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn the_fake_answers_each_trouble_by_its_own_kind() {
    let mut folders = fake();
    folders.with_trouble(Some(Trouble::Missing));
    assert_eq!(
        folders.open("repo", "main", 1).expect_err("missing").kind(),
        std::io::ErrorKind::NotFound
    );
    folders.with_trouble(None);
    folders.missing();
    assert_eq!(
        folders.open("repo", "main", 1).expect_err("missing").kind(),
        std::io::ErrorKind::NotFound
    );
    folders.unsupported();
    assert_eq!(
        folders
            .open("repo", "main", 1)
            .expect_err("unsupported")
            .kind(),
        std::io::ErrorKind::Unsupported
    );
    folders.refuse();
    assert_eq!(
        folders.open("repo", "main", 1).expect_err("refused").kind(),
        std::io::ErrorKind::PermissionDenied
    );
}

fn a_gate_pass(id: &str) -> OutsideEvent {
    OutsideEvent::new(
        "repo",
        id,
        OutsideKind::GatePassed {
            sha: String::from("abc"),
            entry: String::from("ok"),
        },
    )
}

/// `OUT-cursor`: with no cursor the fake starts now, and from a cursor it
/// answers each event once.
#[test]
fn the_fake_observes_outside_events_from_a_cursor() {
    let mut folders = fake();
    folders.outside(a_gate_pass("gate-old"));
    let (none, cursor) = folders.observe("repo", None).expect("observe");
    assert_eq!(none, []);
    folders.outside(a_gate_pass("gate-new"));
    let (events, next) = folders.observe("repo", Some(&cursor)).expect("observe");
    assert_eq!(events, [a_gate_pass("gate-new")]);
    let (again, _) = folders.observe("repo", Some(&next)).expect("observe again");
    assert_eq!(again, []);
}

/// `FOLD-tests`: the contract suite, over the fake.
#[test]
fn fold_calls_the_fakes_merge_lands_on_the_branch_it_names() {
    a_merge_lands_on_the_branch_it_names(&mut fake(), "abc");
}
