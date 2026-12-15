// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! An accept lands on the folder's branch and takes nothing of the person's
//! (`FOLD-calls`, `FOLD-write`): real repositories, with the person in the
//! middle of something.

mod common;

use common::{Scratch, git, put, repo_with};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use thread_flow_ports::Folder;
use thread_flow_ports::folder::Merge;
use thread_flow_server::folder::GitFolders;
use thread_flow_testkit::folder_contract::a_merge_lands_on_the_branch_it_names;

/// A folder on `main` and the commit of card 1, which changed `notes.txt`
/// from `before` to `after`.
struct Bench {
    scratch: Scratch,
    root: PathBuf,
    folders: GitFolders,
    sha: String,
}

fn bench(test: &str) -> Bench {
    let files = [("notes.txt", "before\n"), ("other.txt", "before\n")];
    let (scratch, root) = repo_with(test, &files);
    let mut folders = GitFolders::new(scratch.join("fallback"));
    folders
        .add_folder("repo", &root, "main", scratch.join("places"))
        .expect("the folder registers");
    let place = folders.open("repo", "main", 1).expect("a place");
    put(&place.root.join("notes.txt"), "after\n");
    let made = folders.commit("repo", 1, "the work").expect("a commit");
    let sha = made.sha().expect("its sha").to_owned();
    Bench {
        scratch,
        root,
        folders,
        sha,
    }
}

impl Bench {
    fn accept(&mut self) -> std::io::Result<Merge> {
        self.folders.merge("repo", "main", &self.sha)
    }

    fn refused(&mut self) -> String {
        self.accept().expect_err("a refusal").to_string()
    }
}

/// Commits `text` as `file` on the branch checked out.
fn commit(root: &Path, file: &str, text: &str) {
    put(&root.join(file), text);
    git(root, &["add", file]);
    git(root, &["commit", "--quiet", "-m", "the person's own"]);
}

fn tip(root: &Path, name: &str) -> String {
    git(root, &["rev-parse", name])
}

/// Everything of the person's that an accept could take: where they stand,
/// what is staged, and what is not.
fn theirs(root: &Path) -> [String; 4] {
    [
        fs::read_to_string(root.join(".git/HEAD")).expect("the head"),
        tip(root, "HEAD"),
        git(root, &["diff", "--cached"]),
        git(root, &["diff"]),
    ]
}

/// Leaves one change staged and another not, in the file the card changed.
fn busy(root: &Path) {
    put(&root.join("notes.txt"), "staged\n");
    git(root, &["add", "notes.txt"]);
    put(&root.join("notes.txt"), "not staged\n");
}

/// Runs git in `root`, which stops at a conflict.
fn stops(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("git runs");
    assert!(!out.status.success(), "git {args:?} stops");
}

/// `FOLD-tests`: the contract suite, over git.
#[test]
fn fold_calls_gits_merge_lands_on_the_branch_it_names() {
    let mut bench = bench("merge-contract");
    git(&bench.root, &["branch", "other"]);
    a_merge_lands_on_the_branch_it_names(&mut bench.folders, &bench.sha);
}

/// `FOLD-calls`: the person works on another branch, or on no branch; `main`
/// moves, and where they stand, their index, and their files do not.
#[rstest::rstest]
#[case::on_another_branch("merge-elsewhere", &["switch", "--quiet", "-c", "mine"])]
#[case::on_a_detached_head("merge-detached", &["switch", "--quiet", "--detach"])]
fn fold_calls_merge_leaves_a_person_elsewhere_alone(#[case] name: &str, #[case] away: &[&str]) {
    let mut bench = bench(name);
    git(&bench.root, away);
    busy(&bench.root);
    let before = theirs(&bench.root);

    assert_eq!(bench.accept().expect("a merge"), Merge::Done);

    assert_eq!(tip(&bench.root, "main"), bench.sha);
    assert_eq!(theirs(&bench.root), before);
}

/// `FOLD-calls`: a branch that went on since the card began gets a merge
/// commit of both, also when it is not checked out.
#[test]
fn fold_calls_merge_joins_a_branch_that_went_on() {
    let mut bench = bench("merge-joined");
    commit(&bench.root, "other.txt", "went on\n");
    let went_on = tip(&bench.root, "main");
    git(&bench.root, &["switch", "--quiet", "-c", "mine"]);

    assert_eq!(bench.accept().expect("a merge"), Merge::Done);

    assert_eq!(tip(&bench.root, "main^1"), went_on);
    assert_eq!(tip(&bench.root, "main^2"), bench.sha);
    assert_eq!(git(&bench.root, &["show", "main:notes.txt"]), "after");
    assert_eq!(git(&bench.root, &["show", "main:other.txt"]), "went on");
}

/// `FOLD-calls`: work the person's own branch holds has not landed on the
/// folder's.
#[test]
fn fold_calls_merge_asks_the_named_branch_what_landed() {
    let mut bench = bench("merge-asked");
    git(&bench.root, &["switch", "--quiet", "-c", "mine"]);
    git(&bench.root, &["merge", "--quiet", "--ff-only", &bench.sha]);

    assert_eq!(bench.accept().expect("a merge"), Merge::Done);

    assert_eq!(tip(&bench.root, "main"), bench.sha);
}

/// `MERGE-conflict`: a conflict with a branch that is not checked out names
/// its files and moves nothing.
#[test]
fn merge_conflict_on_a_branch_not_checked_out_moves_nothing() {
    let mut bench = bench("merge-conflict-elsewhere");
    commit(&bench.root, "notes.txt", "went on\n");
    let main = tip(&bench.root, "main");
    git(&bench.root, &["switch", "--quiet", "-c", "mine"]);
    busy(&bench.root);
    let before = theirs(&bench.root);

    let answer = bench.accept().expect("an answer");

    assert_eq!(answer, Merge::Conflict(vec![PathBuf::from("notes.txt")]));
    assert_eq!(tip(&bench.root, "main"), main);
    assert_eq!(theirs(&bench.root), before);
}

/// `FOLD-calls`: a branch checked out in another worktree of the folder is
/// not moved under it; the refusal says where it is.
#[test]
fn fold_calls_merge_refuses_a_branch_another_worktree_has() {
    let mut bench = bench("merge-worktree");
    let main = tip(&bench.root, "main");
    git(&bench.root, &["switch", "--quiet", "-c", "mine"]);
    let second = bench.scratch.join("second");
    let at = second.to_string_lossy();
    git(&bench.root, &["worktree", "add", "--quiet", &at, "main"]);

    let why = bench.refused();

    assert!(why.contains("second"), "{why}");
    assert!(why.contains("accept again"), "{why}");
    assert_eq!(tip(&bench.root, "main"), main);
    assert_eq!(git(&second, &["status", "--porcelain"]), "");
}

/// `FOLD-write`: uncommitted work in a file the card did not change stays
/// as it is, and the merge lands beside it.
#[test]
fn fold_write_merge_lands_beside_uncommitted_work() {
    let mut bench = bench("merge-beside");
    put(&bench.root.join("other.txt"), "mine\n");
    put(&bench.root.join("new.txt"), "mine too\n");

    assert_eq!(bench.accept().expect("a merge"), Merge::Done);

    assert_eq!(tip(&bench.root, "HEAD"), bench.sha);
    assert_eq!(
        git(&bench.root, &["status", "--porcelain"]),
        "M other.txt\n?? new.txt"
    );
}

/// `FOLD-write`: uncommitted work in a file the card changed is kept, and
/// the refusal names the file and what to do.
#[test]
fn fold_write_merge_refuses_to_write_over_uncommitted_work() {
    let mut bench = bench("merge-over");
    busy(&bench.root);
    let before = theirs(&bench.root);

    let why = bench.refused();

    assert!(why.contains("notes.txt"), "{why}");
    assert!(why.contains("accept again"), "{why}");
    assert_eq!(theirs(&bench.root), before);
}

/// `FOLD-write`: a merge the person is in the middle of is theirs; an
/// accept does not end it.
#[test]
fn fold_write_merge_leaves_the_persons_unfinished_merge() {
    let mut bench = bench("merge-unfinished");
    git(&bench.root, &["switch", "--quiet", "-c", "mine"]);
    commit(&bench.root, "other.txt", "on mine\n");
    git(&bench.root, &["switch", "--quiet", "main"]);
    commit(&bench.root, "other.txt", "on main\n");
    stops(&bench.root, &["merge", "mine"]);
    put(&bench.root.join("other.txt"), "half solved\n");

    let answer = bench.accept();

    assert_eq!(
        fs::read_to_string(bench.root.join("other.txt")).expect("the file"),
        "half solved\n"
    );
    assert!(bench.root.join(".git/MERGE_HEAD").exists());
    let why = answer.expect_err("a refusal").to_string();
    assert!(why.contains("accept again"), "{why}");
}

/// `FOLD-calls`: a folder that has no branch of that name says so.
#[test]
fn fold_calls_merge_refuses_a_branch_that_is_not_there() {
    let mut bench = bench("merge-no-branch");
    let why = bench
        .folders
        .merge("repo", "trunk", &bench.sha)
        .expect_err("a refusal")
        .to_string();
    assert!(why.contains("no branch trunk"), "{why}");
}

/// `FOLD-write`: a branch the person is rebasing is theirs until they are
/// done.
#[test]
fn fold_write_merge_refuses_a_branch_being_rebased() {
    let mut bench = bench("merge-rebase");
    git(&bench.root, &["switch", "--quiet", "-c", "mine"]);
    commit(&bench.root, "other.txt", "on mine\n");
    git(&bench.root, &["switch", "--quiet", "main"]);
    commit(&bench.root, "other.txt", "on main\n");
    let main = tip(&bench.root, "main");
    stops(&bench.root, &["rebase", "mine"]);
    let before = fs::read_to_string(bench.root.join("other.txt")).expect("the file");

    let why = bench.refused();

    assert!(why.contains("accept again"), "{why}");
    assert_eq!(tip(&bench.root, "main"), main);
    assert_eq!(
        fs::read_to_string(bench.root.join("other.txt")).expect("the file"),
        before
    );
}
