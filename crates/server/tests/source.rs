// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The source port's adapter over a real folder: a card works in the
//! working folder in place, thread-flow makes no copy, branch or worktree,
//! and landing and discarding change nothing.

mod common;

use common::{Scratch, git, put, repo_with};
use std::fs;
use std::path::{Path, PathBuf};
use thread_flow_ports::{Landed, Source};
use thread_flow_server::source::FolderSource;

fn text(path: &Path) -> String {
    fs::read_to_string(path).expect("the file")
}

fn rel(path: &str) -> PathBuf {
    PathBuf::from(path)
}

/// Writes `text` where the source says the card writes `path`.
fn card_writes(source: &mut dyn Source, card: u64, path: &str, text: &str) {
    let place = source.write_place(card, &rel(path)).expect("a place");
    put(&place, text);
}

/// A plain folder with `a.txt` in it, and the source over it.
fn folder(test: &str) -> (Scratch, FolderSource) {
    let scratch = Scratch::new(test);
    put(&scratch.join("root/a.txt"), "before");
    let source = FolderSource::new(scratch.join("root"));
    (scratch, source)
}

/// A repo with two files committed on `main`, and the source over it.
fn repo(test: &str) -> (Scratch, PathBuf, FolderSource) {
    let (scratch, root) = repo_with(test, &[("notes.txt", "before\n"), ("other.txt", "other\n")]);
    let source = FolderSource::new(root.clone());
    (scratch, root, source)
}

#[test]
fn a_write_reaches_the_working_folder_at_once() {
    let (scratch, mut source) = folder("in-place-write");
    source.open(1).expect("open");
    card_writes(&mut source, 1, "a.txt", "after");
    assert_eq!(text(&scratch.join("root/a.txt")), "after");
}

#[test]
fn a_card_reads_the_working_folders_own_file() {
    let (scratch, source) = folder("in-place-read");
    let place = source.read_place(1, &rel("a.txt")).expect("a place");
    assert_eq!(place, scratch.join("root/a.txt"));
}

#[test]
fn cards_see_each_others_writes() {
    let (_scratch, mut source) = folder("in-place-shared");
    card_writes(&mut source, 1, "a.txt", "from card 1");
    let place = source.read_place(2, &rel("a.txt")).expect("a place");
    assert_eq!(text(&place), "from card 1");
}

#[test]
fn a_script_runs_in_the_working_folder() {
    let (scratch, source) = folder("in-place-workdir");
    assert_eq!(source.workdir(1), Some(scratch.join("root")));
}

#[test]
fn opening_a_folder_that_is_not_there_is_not_found() {
    let scratch = Scratch::new("in-place-gone");
    let mut source = FolderSource::new(scratch.join("nowhere"));
    let err = source.open(1).expect_err("not there");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn landing_lands_nothing_and_keeps_the_write() {
    let (scratch, mut source) = folder("in-place-land");
    card_writes(&mut source, 1, "a.txt", "after");
    let landed = source.land(1, "the work").expect("land");
    assert_eq!(landed, Landed::Nothing);
    assert_eq!(text(&scratch.join("root/a.txt")), "after");
}

#[test]
fn discarding_keeps_the_write() {
    let (scratch, mut source) = folder("in-place-discard");
    card_writes(&mut source, 1, "a.txt", "after");
    source.discard(1).expect("discard");
    assert_eq!(text(&scratch.join("root/a.txt")), "after");
}

#[test]
fn no_change_is_kept_by_thread_flow() {
    let (_scratch, mut source) = folder("in-place-changed");
    card_writes(&mut source, 1, "a.txt", "after");
    assert_eq!(source.changed(1).expect("changed"), Vec::<PathBuf>::new());
}

#[test]
fn opening_a_card_in_a_repo_makes_no_branch() {
    let (_scratch, root, mut source) = repo("in-place-no-branch");
    source.open(1).expect("open");
    assert_eq!(git(&root, &["branch", "--format=%(refname:short)"]), "main");
}

#[test]
fn opening_a_card_in_a_repo_makes_no_worktree() {
    let (_scratch, root, mut source) = repo("in-place-no-worktree");
    source.open(1).expect("open");
    assert_eq!(
        git(&root, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );
}

#[test]
fn landing_in_a_repo_makes_no_commit() {
    let (_scratch, root, mut source) = repo("in-place-no-commit");
    let before = git(&root, &["rev-parse", "HEAD"]);
    card_writes(&mut source, 1, "notes.txt", "after\n");
    source.land(1, "the work").expect("land");
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), before);
}

#[test]
fn the_list_holds_files_and_folders_in_order() {
    let (scratch, source) = folder("in-place-list");
    put(&scratch.join("root/src/b.rs"), "");
    assert_eq!(
        source.list(1, &rel("")).expect("list"),
        vec!["a.txt", "src/"]
    );
}

#[test]
fn a_folder_that_is_not_there_is_not_found() {
    let (_scratch, source) = folder("in-place-none");
    let err = source.list(1, &rel("nope")).expect_err("not there");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn files_of_a_folder_that_is_not_there_are_not_found() {
    let (_scratch, source) = folder("in-place-files-none");
    assert!(source.files(1, &rel("nope")).is_err());
}

#[test]
fn files_in_a_plain_folder_leave_out_git_and_node_modules() {
    let (scratch, source) = folder("in-place-never");
    put(&scratch.join("root/.git/HEAD"), "");
    put(&scratch.join("root/web/node_modules/x/index.js"), "");
    assert_eq!(
        source.files(1, &rel("")).expect("files"),
        vec![rel("a.txt")]
    );
}

#[test]
fn files_under_a_folder_keep_the_folders_path() {
    let (scratch, source) = folder("in-place-under");
    put(&scratch.join("root/src/b.rs"), "");
    assert_eq!(
        source.files(1, &rel("src")).expect("files"),
        vec![rel("src/b.rs")]
    );
}

#[test]
fn files_in_a_repo_leave_out_what_git_ignores_and_keep_new_files() {
    let (_scratch, root, mut source) = repo("in-place-git-files");
    put(&root.join(".gitignore"), "target/\n");
    card_writes(&mut source, 1, "target/debug/big", "built");
    card_writes(&mut source, 1, "src/new.rs", "fn x() {}\n");
    assert_eq!(
        source.files(1, &rel("")).expect("files"),
        vec![
            rel(".gitignore"),
            rel("notes.txt"),
            rel("other.txt"),
            rel("src/new.rs")
        ]
    );
}

#[test]
fn the_source_records_the_places_it_hands_out() {
    let (_scratch, mut source) = folder("in-place-places");
    let recorder = source.recorder();
    source.read_place(1, &rel("a.txt")).expect("a place");
    card_writes(&mut source, 1, "b.txt", "written");
    recorder.read(1, &rel("c.txt"));
    assert_eq!(recorder.of(1).read, vec![rel("a.txt"), rel("c.txt")]);
    assert_eq!(recorder.of(1).wrote, vec![rel("b.txt")]);
}

#[test]
fn a_path_a_card_writes_takes_it_off_the_places_it_read() {
    let (_scratch, mut source) = folder("in-place-places-write");
    source.read_place(1, &rel("a.txt")).expect("a place");
    card_writes(&mut source, 1, "a.txt", "after");
    let places = source.recorder().of(1);
    assert!(places.read.is_empty());
    assert_eq!(places.wrote, vec![rel("a.txt")]);
}

#[test]
fn discarding_a_card_forgets_the_places_it_used() {
    let (_scratch, mut source) = folder("in-place-places-discard");
    card_writes(&mut source, 1, "a.txt", "after");
    source.discard(1).expect("discard");
    assert!(source.recorder().of(1).is_empty());
}

#[test]
fn one_cards_places_are_not_anothers() {
    let (_scratch, mut source) = folder("in-place-places-two");
    card_writes(&mut source, 1, "a.txt", "one");
    assert!(source.recorder().of(2).is_empty());
}
