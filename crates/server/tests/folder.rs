// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The folder seam's git adapter (`specs/06-resources.md`, `FOLD-*`): a card's
//! place is a worktree under the root, and no call writes the folder's own
//! checkout or its default branch.

mod common;

use common::{Scratch, git, put, repo_with};
use std::fs;
use std::path::{Path, PathBuf};
use thread_flow_domain::resource::Source;
use thread_flow_ports::Folder;
use thread_flow_ports::folder::{Committed, Merge};
use thread_flow_server::folder::GitFolders;
use thread_flow_service::resources::{Folder as FolderBody, MergePolicy};

fn body(id: &str, root: &Path, place_root: Option<&Path>) -> FolderBody {
    FolderBody {
        id: id.to_owned(),
        name: id.to_owned(),
        location: thread_flow_ports::Location::local(root),
        remote: None,
        branch: String::from("main"),
        gate: vec![String::from("true")],
        place_root: place_root.map(thread_flow_ports::Location::local),
        merge: MergePolicy::Person,
        source: Source::User,
    }
}

fn adapter(test: &str, place: &str) -> (Scratch, PathBuf, GitFolders) {
    let (scratch, root) = repo_with(test, &[("notes.txt", "before\n")]);
    let mut folders = GitFolders::new(scratch.path().join(place));
    folders
        .register(&body("repo", &root, Some(&scratch.join(place))))
        .expect("the folder registers");
    (scratch, root, folders)
}

fn committed(folders: &mut GitFolders) -> (thread_flow_ports::folder::Place, String) {
    let place = folders.open("repo", "main", 1).expect("open");
    put(&place.root.join("notes.txt"), "after\n");
    let sha = folders
        .commit("repo", 1, "the work")
        .expect("commit")
        .sha()
        .expect("a commit")
        .to_owned();
    (place, sha)
}

#[test]
fn fold_place_a_card_gets_a_worktree_under_the_root() {
    let (scratch, root, mut folders) = adapter("fold-open", "places");
    let place = folders.open("repo", "main", 1).expect("open");
    assert_eq!(place.root, scratch.join("places/1"));
    assert_eq!(place.head, git(&root, &["rev-parse", "HEAD"]));
    assert_eq!(
        git(&root, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        2
    );
}

#[test]
fn fold_place_opening_twice_keeps_one_place() {
    let (_scratch, _root, mut folders) = adapter("fold-open-twice", "places");
    let first = folders.open("repo", "main", 1).expect("open");
    let second = folders.open("repo", "main", 1).expect("open again");
    assert_eq!(first, second);
}

#[test]
fn fold_calls_commit_answers_a_sha_then_head_reads_it() {
    let (scratch, _root, mut folders) = adapter("fold-commit", "places");
    let place = folders.open("repo", "main", 1).expect("open");
    put(&place.root.join("notes.txt"), "after\n");
    let committed = folders.commit("repo", 1, "the work").expect("commit");
    let sha = committed.sha().expect("a commit");
    assert_eq!(folders.head("repo", 1).expect("head").sha, sha);
    assert_eq!(sha, git(&scratch.join("places/1"), &["rev-parse", "HEAD"]));
}

#[test]
fn fold_calls_commit_answers_nothing_when_no_file_changed() {
    let (_scratch, _root, mut folders) = adapter("fold-nothing", "places");
    folders.open("repo", "main", 1).expect("open");
    assert_eq!(
        folders.commit("repo", 1, "no work").expect("commit"),
        Committed::Nothing
    );
}

#[test]
fn fold_push_refuses_the_default_branch() {
    let (_scratch, _root, mut folders) = adapter("fold-push-default", "places");
    let (place, sha) = committed(&mut folders);
    let err = folders
        .push("repo", 1, "main", &sha)
        .expect_err("the default branch is refused");
    assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(git(&place.root.join("."), &["rev-parse", "HEAD"]), sha);
}

#[test]
fn fold_push_puts_the_place_on_another_branch() {
    let (scratch, root, mut folders) = adapter("fold-push-branch", "places");
    let (_place, sha) = committed(&mut folders);
    folders.push("repo", 1, "work", &sha).expect("push");
    assert_eq!(git(&root, &["rev-parse", "refs/heads/work"]), sha);
    assert_eq!(
        git(&root, &["rev-parse", "main"]),
        git(&root, &["rev-parse", "HEAD"])
    );
    assert!(scratch.join("places/1").is_dir());
}

#[test]
fn fold_merge_lands_once_and_then_answers_already() {
    let (_scratch, root, mut folders) = adapter("fold-merge", "places");
    let (_place, sha) = committed(&mut folders);
    assert_eq!(
        folders.merge("repo", "main", &sha).expect("merge"),
        Merge::Done
    );
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), sha);
    assert_eq!(
        folders.merge("repo", "main", &sha).expect("merge again"),
        Merge::Already
    );
}

#[test]
fn fold_calls_forget_removes_the_place_and_keeps_the_branch() {
    let (scratch, root, mut folders) = adapter("fold-forget", "places");
    let (_place, sha) = committed(&mut folders);
    folders.push("repo", 1, "work", &sha).expect("push");
    folders.forget("repo", 1).expect("forget");
    assert!(!scratch.join("places/1").exists());
    assert_eq!(git(&root, &["rev-parse", "refs/heads/work"]), sha);
}

#[test]
fn fold_calls_observe_answers_what_happened_outside() {
    let (_scratch, root, mut folders) = adapter("fold-observe", "places");
    let (_, cursor) = folders.observe("repo", 0).expect("observe");
    put(&root.join("outside.txt"), "outside\n");
    git(&root, &["add", "outside.txt"]);
    git(&root, &["commit", "--quiet", "-m", "outside"]);
    let (facts, next) = folders.observe("repo", cursor).expect("observe again");
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].sha, git(&root, &["rev-parse", "HEAD"]));
    assert!(next > cursor);
}

#[test]
fn fold_unsupported_a_document_set_has_no_place() {
    let scratch = Scratch::new("fold-doc");
    let root = scratch.join("docs");
    fs::create_dir_all(&root).expect("the document set");
    let mut folders = GitFolders::new(scratch.join("places"));
    folders
        .register(&body("docs", &root, None))
        .expect("a document set registers");
    let err = folders.open("docs", "", 1).expect_err("no place");
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
}

#[test]
fn fold_one_card_refuses_a_second_folder() {
    let (scratch, root, mut folders) = adapter("fold-one-card", "places");
    folders
        .register(&body("other", &root, Some(&scratch.join("other-places"))))
        .expect("the second folder registers");
    folders.open("repo", "main", 1).expect("the first place");
    let err = folders
        .open("other", "main", 1)
        .expect_err("one card names one folder");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn fold_place_two_cards_two_folders_have_two_places() {
    let (scratch, root, mut folders) = adapter("fold-two", "places-a");
    folders
        .register(&body("other", &root, Some(&scratch.join("places-b"))))
        .expect("the second folder registers");
    let one = folders.open("repo", "main", 1).expect("the first place");
    let two = folders.open("other", "main", 2).expect("the second place");
    assert_eq!(one.root, scratch.join("places-a/1"));
    assert_eq!(two.root, scratch.join("places-b/2"));
    assert_ne!(one.root, two.root);
}

#[test]
fn fold_gone_a_location_that_stops_existing_is_a_named_failure() {
    let (scratch, root, mut folders) = adapter("fold-gone", "places");
    folders.open("repo", "main", 1).expect("open");
    fs::remove_dir_all(&root).expect("the folder goes");
    let err = folders
        .open("repo", "main", 1)
        .expect_err("the folder is gone");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert!(!err.to_string().is_empty());
    assert!(scratch.join("places/1").is_dir());
}
