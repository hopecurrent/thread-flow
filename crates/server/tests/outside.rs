// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What a person does with git in their own folder, as the cards see it
//! (`OUT-*` in `specs/03-service.md`, `FOLD-calls` in
//! `specs/06-resources.md`): a real repository, the git adapter, and the
//! core together.

mod common;
#[path = "common/desk.rs"]
mod desk;

use common::git;
use desk::Desk;

/// A desk whose folder was polled once, with one card at work.
fn watched(test: &str) -> (Desk, u64) {
    let mut desk = Desk::new(test);
    desk.poll();
    let card = desk.card();
    (desk, card)
}

#[test]
fn out_merged_a_characters_own_commit_is_not_a_merge() {
    let (mut desk, card) = watched("out-own-commit");
    desk.work(card);
    desk.poll();
    assert_eq!(desk.merges(), []);
}

#[test]
fn out_unmatched_a_persons_commit_to_main_is_no_cards() {
    let (mut desk, card) = watched("out-person-commit");
    desk.commit("shopping.txt");
    desk.poll();
    assert_eq!(desk.merges(), []);
    assert_eq!(desk.view(card).last_event, None);
}

#[test]
fn out_cursor_a_new_folders_old_history_is_not_news() {
    let mut desk = Desk::new("out-new-folder");
    desk.commit("long-ago.txt");
    let card = desk.card();
    desk.poll();
    assert_eq!(desk.merges(), []);
    assert_eq!(desk.view(card).last_event, None);
}

#[test]
fn out_cursor_a_merge_after_a_branch_was_deleted_is_seen() {
    let mut desk = Desk::new("out-branch-deleted");
    git(&desk.root, &["switch", "--quiet", "--create", "old"]);
    desk.commit("one.txt");
    desk.commit("two.txt");
    git(&desk.root, &["switch", "--quiet", "main"]);
    desk.poll();
    let card = desk.card();
    git(&desk.root, &["branch", "--quiet", "-D", "old"]);
    let sha = desk.work(card);
    git(&desk.root, &["merge", "--quiet", "--ff-only", &sha]);
    desk.poll();
    assert_eq!(desk.merges(), [(card, String::from("main"), sha)]);
}

/// `OUT-wake`: the person merges the card's branch by hand, with a merge
/// commit, and deletes the branch before the poller looks.
#[test]
fn out_merged_a_merge_by_hand_is_kept_once() {
    let (mut desk, card) = watched("out-by-hand");
    let sha = desk.work(card);
    desk.poll();
    desk.commit("shopping.txt");
    let branch = format!("card-{card}");
    git(&desk.root, &["merge", "--quiet", "--no-edit", &branch]);
    git(&desk.root, &["branch", "--quiet", "-d", &branch]);
    desk.poll();
    desk.commit("later.txt");
    desk.poll();
    assert_eq!(desk.merges(), [(card, String::from("main"), sha)]);
}

/// `OUT-wake`, `MERGE-after`: the person accepts the card, so the merge is
/// kept already, and the poller's push and merge change nothing.
#[test]
fn out_merged_a_merge_an_accept_kept_is_not_kept_again() {
    let (mut desk, card) = watched("out-accepted");
    let sha = desk.work(card);
    desk.pass(card);
    desk.accept(card);
    let before = desk.entries().len();
    desk.poll();
    assert_eq!(desk.entries().len(), before);
    assert_eq!(desk.merges(), [(card, String::from("main"), sha)]);
}

/// `OUT-wake`, `MERGE-after`, `FOLD-calls`: the character's own commit on its
/// card's branch is not taken for a merge; the person's accept lands it on
/// the folder's branch, and the poller that then sees `main` hold that commit
/// keeps no second merge.
#[test]
fn out_merged_the_characters_own_commit_is_merged_by_the_accept_once() {
    let (mut desk, card) = watched("out-own-commit-accepted");
    let sha = desk.work(card);
    desk.poll();
    assert_eq!(
        desk.merges(),
        [],
        "the character's own commit is not a merge"
    );
    desk.pass(card);
    desk.accept(card);
    assert_eq!(git(&desk.root, &["rev-parse", "main"]), sha);
    assert_eq!(git(&desk.root, &["show", "main:notes.txt"]), "after");
    assert_eq!(desk.merges(), [(card, String::from("main"), sha.clone())]);
    let before = desk.entries().len();
    desk.poll();
    assert_eq!(desk.entries().len(), before);
    assert_eq!(desk.merges(), [(card, String::from("main"), sha)]);
}

/// `OUT-card`: a card opened on a commit of the person's the poller has not
/// seen yet stands on that commit, and did not make it.
#[test]
fn out_merged_the_commit_a_card_starts_from_is_not_its_merge() {
    let mut desk = Desk::new("out-starts-from");
    desk.poll();
    let sha = desk.commit("shopping.txt");
    let card = desk.card();
    assert_eq!(desk.view(card).head, Some(sha));
    desk.poll();
    assert_eq!(desk.merges(), []);
}

/// `OUT-cursor`: the person rewrites their last commit.
#[test]
fn out_cursor_a_rewritten_branch_is_not_replayed() {
    let mut desk = Desk::new("out-rewritten");
    desk.commit("shopping.txt");
    desk.poll();
    let card = desk.card();
    git(
        &desk.root,
        &["commit", "--quiet", "--amend", "-m", "other words"],
    );
    desk.poll();
    assert_eq!(desk.merges(), []);
    assert_eq!(desk.view(card).last_event, None);
}

/// `OUT-cursor`: a poll that finds nothing writes nothing.
#[test]
fn out_cursor_a_poll_with_no_news_leaves_the_ledger() {
    let (mut desk, card) = watched("out-no-news");
    desk.work(card);
    desk.poll();
    let before = desk.ledger();
    desk.poll();
    assert!(before.is_some());
    assert_eq!(desk.ledger(), before);
}

/// `OUT-cursor`: a ledger of an earlier release holds a count of commits and
/// the last fact of each folder. Its folder starts now, and the next merge
/// is seen.
#[test]
fn out_cursor_an_old_count_starts_at_the_branches_of_now() {
    let old = r#"{"applied":[],"cards":{},"folders":{"repo":{"id":"a","external_id":"a","folder":"repo","kind":"merged","sha":"a","applied":true}},"cursors":{"repo":1}}"#;
    let mut desk = Desk::with("out-old-count", Some(old), None);
    desk.commit("shopping.txt");
    let card = desk.card();
    desk.poll();
    assert_eq!(desk.merges(), []);
    assert_eq!(desk.view(card).last_event, None);
    let sha = desk.work(card);
    git(&desk.root, &["merge", "--quiet", "--ff-only", &sha]);
    desk.poll();
    assert_eq!(desk.merges(), [(card, String::from("main"), sha)]);
}

/// `FOLD-calls`: the card's branch is only on the folder's remote, where the
/// run pushed it, and the person merges it from there.
#[test]
fn out_merged_a_branch_on_the_remote_is_seen() {
    let mut desk = Desk::with("out-remote", None, Some("origin"));
    let far = desk.scratch.join("far.git");
    let far = far.to_str().expect("a path");
    git(&desk.root, &["init", "--quiet", "--bare", far]);
    git(&desk.root, &["remote", "add", "origin", far]);
    desk.poll();
    let card = desk.card();
    let sha = desk.work(card);
    let branch = format!("origin/card-{card}");
    git(&desk.root, &["merge", "--quiet", "--ff-only", &branch]);
    desk.poll();
    assert_eq!(desk.merges(), [(card, String::from("main"), sha)]);
}
