// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The knowledge seam's answers (`specs/10-knowledge.md`, `KB-*`).

use thread_flow_ports::knowledge::{
    FolderRev, Hit, IndexCondition, IndexKind, IndexRun, IndexState, Lines,
};

#[test]
fn kb_kind_names_the_two_index_kinds() {
    assert_eq!(IndexKind::named("lexical"), Ok(IndexKind::Lexical));
    assert_eq!(IndexKind::named("embedding"), Ok(IndexKind::Embedding));
    assert!(IndexKind::named("other").is_err());
    assert_eq!(IndexKind::default(), IndexKind::Lexical);
}

#[test]
fn kb_state_names_the_four_conditions() {
    for (word, condition) in [
        ("fresh", IndexCondition::Fresh),
        ("stale", IndexCondition::Stale),
        ("rebuilding", IndexCondition::Rebuilding),
        ("failed", IndexCondition::Failed),
    ] {
        assert_eq!(IndexCondition::named(word), Ok(condition));
        assert_eq!(condition.word(), word);
    }
    assert!(IndexCondition::named("other").is_err());
}

#[test]
fn kb_state_carries_each_folders_revision_and_compares_to_its_condition() {
    let state = IndexState::fresh(vec![FolderRev {
        folder: String::from("code"),
        rev: String::from("abc"),
    }]);
    assert_eq!(state, IndexState::Fresh);
    assert_eq!(state, IndexCondition::Fresh);
    assert_eq!(state.condition(), IndexCondition::Fresh);
    assert!(state.is_fresh());
    assert_eq!(state.rev_of("code").map(String::as_str), Some("abc"));
    assert_eq!(state.rev_of("docs"), None);
    assert_eq!(IndexState::Failed, IndexState::failed("no").condition());
}

#[test]
fn kb_run_a_fresh_run_holds_the_revisions_it_indexed() {
    let folders = vec![FolderRev {
        folder: String::from("docs"),
        rev: String::from("digest"),
    }];
    let run = IndexRun::fresh("reference", IndexKind::Lexical, folders.clone());
    assert!(run.is_fresh());
    assert_eq!(run.folders, folders);
    assert_eq!(run.state.rev_of("docs").map(String::as_str), Some("digest"));
}

#[test]
fn kb_hit_is_a_pointer_with_lines_and_no_content() {
    let hit = Hit {
        folder: String::from("code"),
        path: String::from("src/lib.rs"),
        rev: String::from("abc"),
        lines: Lines::new(3, 5),
        score: 2.0,
    };
    assert_eq!(
        hit.pointer(),
        ("code", "src/lib.rs", "abc", Lines::new(3, 5))
    );
    assert_eq!(hit.start(), 3);
    assert_eq!(hit.end(), 5);
    assert_eq!(hit.lines.count(), 3);
    assert!(hit.lines.holds(4));
    assert!(!hit.lines.holds(6));
    let (start, end): (usize, usize) = hit.lines.into();
    assert_eq!((start, end), (3, 5));
    assert_eq!(Lines::from((3, 5)), hit.lines);
    assert_eq!(Lines::new(1, 2).start(), 1);
    assert_eq!(Lines::new(1, 2).end(), 2);
}
