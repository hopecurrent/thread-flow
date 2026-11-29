// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The core over a source with scratch areas: a card's run reads
//! and writes its own scratch area, its change lands when the person
//! accepts the card, and withdrawing the card deletes the scratch area.

mod common;

use common::{Kit, kit_with_source, read_file, settings_with, write_file};
use serde_json::json;
use std::path::PathBuf;
use thread_flow_ports::host::{HostError, Outcome, Question};
use thread_flow_protocol::{
    Action, ActionKind, DoerChoice, ErrorKind, Intent, Permission, StateName, View,
};
use thread_flow_service::fakes::FakeSource;
use thread_flow_service::permissions::Permissions;
use thread_flow_service::runs::run_id;
use thread_flow_service::search::{LINE_SHOWN, LINES_MOST, shown};

/// A core whose cards work in the fake source's scratch areas, with the
/// host up, every file step alone, and one character card at work.
fn working() -> (Kit, FakeSource, u64) {
    let permissions = Permissions::none().with(ActionKind::ChangeFile, Permission::Alone);
    let source = FakeSource::new(PathBuf::from(common::FOLDER));
    let mut kit = kit_with_source(settings_with(permissions), Box::new(source.clone()));
    kit.ready();
    let card = kit.new_card("tidy the notes", DoerChoice::Character, &[]);
    assert_eq!(kit.started(), vec![run_id(card)]);
    (kit, source, card)
}

fn granted(kit: &mut Kit, card: u64, tool: &str) {
    assert_eq!(
        kit.permit(card, tool, json!({ "path": "notes.txt" })),
        Outcome::Allowed
    );
}

fn calls(source: &FakeSource) -> Vec<String> {
    source.held().lock().expect("the lock").calls.clone()
}

fn reported(kit: &mut Kit, card: u64) {
    kit.settle_done(card, "tidied");
    assert_eq!(kit.card(card).state, StateName::ReportedDone);
}

fn accept(kit: &mut Kit, card: u64) -> Vec<View> {
    kit.intent(Intent::Move {
        card,
        action: Action::Accept,
    })
}

#[test]
fn starting_a_card_opens_its_scratch_area() {
    let (_kit, source, card) = working();
    assert_eq!(calls(&source), vec![format!("open {card}")]);
}

/// Thread Flow writes in the card's place, never inside the folder's own checkout
/// (`FOLD-write`).
#[test]
fn a_write_goes_to_the_scratch_area_and_not_the_working_folder() {
    let (mut kit, _source, card) = working();
    kit.files.put("/work/notes.txt", b"before");
    granted(&mut kit, card, "write");
    assert_eq!(
        kit.ask(card, write_file("notes.txt", "after")),
        Outcome::Done
    );
    assert_eq!(kit.files.text("/work/notes.txt"), "before");
    let scratch = FakeSource::scratch(card).join("notes.txt");
    assert_eq!(kit.files.text(&scratch.display().to_string()), "after");
}

#[test]
fn a_read_after_a_write_reads_the_cards_own_copy() {
    let (mut kit, _source, card) = working();
    kit.files.put("/work/notes.txt", b"before");
    granted(&mut kit, card, "read");
    granted(&mut kit, card, "write");
    let before = kit.ask(card, read_file("notes.txt"));
    assert!(matches!(before, Outcome::Bytes { ref base64 } if base64 == "YmVmb3Jl"));
    kit.ask(card, write_file("notes.txt", "after"));
    let after = kit.ask(card, read_file("notes.txt"));
    assert!(matches!(after, Outcome::Bytes { ref base64 } if base64 == "YWZ0ZXI="));
}

#[test]
fn accepting_a_card_lands_its_change() {
    let (mut kit, source, card) = working();
    granted(&mut kit, card, "write");
    kit.ask(card, write_file("notes.txt", "after"));
    reported(&mut kit, card);
    accept(&mut kit, card);
    assert_eq!(kit.card(card).state, StateName::Accepted);
    assert!(calls(&source).contains(&format!("land {card}")));
    assert!(source.held().lock().expect("the lock").cards.is_empty());
}

#[test]
fn a_conflict_refuses_the_accept_and_names_the_file() {
    let (mut kit, source, card) = working();
    granted(&mut kit, card, "write");
    kit.ask(card, write_file("notes.txt", "after"));
    reported(&mut kit, card);
    source.held().lock().expect("the lock").conflict = vec![PathBuf::from("notes.txt")];
    let views = accept(&mut kit, card);
    match views.as_slice() {
        [View::Failed(failed)] => {
            assert_eq!(failed.error, ErrorKind::Refused);
            assert!(failed.text.contains("notes.txt"), "{}", failed.text);
        }
        other => panic!("a failure, not {other:?}"),
    }
    assert_eq!(kit.card(card).state, StateName::ReportedDone);
}

#[test]
fn a_landing_the_device_refuses_refuses_the_accept() {
    let (mut kit, source, card) = working();
    reported(&mut kit, card);
    source.held().lock().expect("the lock").broken = true;
    let views = accept(&mut kit, card);
    assert!(matches!(views.as_slice(), [View::Failed(_)]), "{views:?}");
    assert_eq!(kit.card(card).state, StateName::ReportedDone);
}

#[test]
fn withdrawing_a_card_discards_its_scratch_area() {
    let (mut kit, source, card) = working();
    granted(&mut kit, card, "write");
    kit.ask(card, write_file("notes.txt", "after"));
    kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    assert!(calls(&source).contains(&format!("discard {card}")));
    assert!(source.held().lock().expect("the lock").cards.is_empty());
}

#[test]
fn sending_a_card_back_keeps_its_scratch_area() {
    let (mut kit, source, card) = working();
    granted(&mut kit, card, "write");
    kit.ask(card, write_file("notes.txt", "after"));
    reported(&mut kit, card);
    kit.intent(Intent::Move {
        card,
        action: Action::Reject,
    });
    let held = source.held();
    let held = held.lock().expect("the lock");
    assert_eq!(
        held.cards.get(&card),
        Some(&vec![PathBuf::from("notes.txt")])
    );
    assert!(
        !held
            .calls
            .iter()
            .any(|call| call.starts_with("land") || call.starts_with("discard"))
    );
}

#[test]
fn a_write_the_source_refuses_fails_as_the_device() {
    let (mut kit, source, card) = working();
    granted(&mut kit, card, "write");
    source.held().lock().expect("the lock").broken = true;
    let outcome = kit.ask(card, write_file("notes.txt", "after"));
    assert!(
        matches!(
            outcome,
            Outcome::Failed {
                error: HostError::Device,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(kit.files.get("/work/notes.txt"), None);
}

// ------------------------------------------------- listing, finding, search

/// The card at work, with these files in the source and a grant to read.
fn seeing(files: &[(&str, &str)]) -> (Kit, FakeSource, u64) {
    let (mut kit, source, card) = working();
    files.iter().for_each(|(path, text)| {
        kit.files.put(&format!("/work/{path}"), text.as_bytes());
        source
            .held()
            .lock()
            .expect("the lock")
            .seen
            .push(PathBuf::from(path));
    });
    granted(&mut kit, card, "read");
    (kit, source, card)
}

fn lines_of(outcome: Outcome) -> (Vec<String>, bool) {
    match outcome {
        Outcome::Lines { lines, more } => (lines, more),
        other => panic!("lines, not {other:?}"),
    }
}

fn search(pattern: &str) -> Question {
    Question::Search {
        path: String::from("."),
        pattern: String::from(pattern),
        glob: None,
        ignore_case: false,
        literal: false,
    }
}

#[test]
fn ls_lists_the_folder_as_the_card_sees_it() {
    let (mut kit, _source, card) = seeing(&[("a.txt", ""), ("src/main.rs", "")]);
    let (names, more) = lines_of(kit.ask(
        card,
        Question::ListDir {
            path: String::new(),
        },
    ));
    assert_eq!(names, vec!["a.txt", "src/"]);
    assert!(!more);
}

#[test]
fn ls_sees_a_file_the_card_wrote() {
    let (mut kit, _source, card) = seeing(&[("a.txt", "")]);
    granted(&mut kit, card, "write");
    kit.ask(card, write_file("b.txt", "new"));
    let (names, _) = lines_of(kit.ask(
        card,
        Question::ListDir {
            path: String::from("."),
        },
    ));
    assert_eq!(names, vec!["a.txt", "b.txt"]);
}

#[test]
fn find_matches_names_at_any_depth_and_paths_under_the_folder() {
    let (mut kit, _source, card) = seeing(&[
        ("a.rs", ""),
        ("src/b.rs", ""),
        ("src/c.ts", ""),
        ("doc/d.rs", ""),
    ]);
    let glob = |path: &str, pattern: &str| Question::Glob {
        path: String::from(path),
        pattern: String::from(pattern),
    };
    let (all, _) = lines_of(kit.ask(card, glob(".", "*.rs")));
    assert_eq!(all, vec!["a.rs", "doc/d.rs", "src/b.rs"]);
    let (under, _) = lines_of(kit.ask(card, glob("src", "*.rs")));
    assert_eq!(under, vec!["b.rs"]);
    let (pathed, _) = lines_of(kit.ask(card, glob(".", "src/*")));
    assert_eq!(pathed, vec!["src/b.rs", "src/c.ts"]);
}

#[test]
fn a_pattern_that_is_not_a_glob_is_refused() {
    let (mut kit, _source, card) = seeing(&[]);
    let outcome = kit.ask(
        card,
        Question::Glob {
            path: String::from("."),
            pattern: String::from("a[b"),
        },
    );
    assert!(matches!(outcome, Outcome::Refused { .. }), "{outcome:?}");
}

#[test]
fn grep_gives_each_matching_line_as_path_line_text() {
    let (mut kit, _source, card) = seeing(&[
        ("a.rs", "fn main() {}\nlet x = 1;\nfn other() {}\n"),
        ("b.txt", "nothing here\n"),
    ]);
    let (found, more) = lines_of(kit.ask(card, search("^fn ")));
    assert_eq!(found, vec!["a.rs:1:fn main() {}", "a.rs:3:fn other() {}"]);
    assert!(!more);
}

#[test]
fn grep_reads_the_cards_own_copy() {
    let (mut kit, _source, card) = seeing(&[("a.txt", "old words\n")]);
    granted(&mut kit, card, "write");
    kit.ask(card, write_file("a.txt", "new words\n"));
    let (found, _) = lines_of(kit.ask(card, search("words")));
    assert_eq!(found, vec!["a.txt:1:new words"]);
}

#[test]
fn grep_takes_a_glob_case_and_literal_text() {
    let (mut kit, _source, card) = seeing(&[("a.rs", "Foo(1)\n"), ("b.ts", "foo(1)\n")]);
    let (found, _) = lines_of(kit.ask(
        card,
        Question::Search {
            path: String::from("."),
            pattern: String::from("foo(1)"),
            glob: Some(String::from("*.rs")),
            ignore_case: true,
            literal: true,
        },
    ));
    assert_eq!(found, vec!["a.rs:1:Foo(1)"]);
}

#[test]
fn grep_on_one_file_searches_only_it() {
    let (mut kit, _source, card) = seeing(&[("a.txt", "hit\n"), ("b.txt", "hit\n")]);
    let (found, _) = lines_of(kit.ask(
        card,
        Question::Search {
            path: String::from("b.txt"),
            pattern: String::from("hit"),
            glob: None,
            ignore_case: false,
            literal: false,
        },
    ));
    assert_eq!(found, vec!["b.txt:1:hit"]);
}

#[test]
fn grep_cuts_its_answer_and_says_more_were_left_out() {
    let many = "hit\n".repeat(LINES_MOST + 5);
    let (mut kit, _source, card) = seeing(&[("a.txt", &many)]);
    let (found, more) = lines_of(kit.ask(card, search("hit")));
    assert_eq!(found.len(), LINES_MOST);
    assert!(more);
}

#[test]
fn grep_cuts_a_long_line_on_a_character_boundary() {
    let line = format!("{}\u{00e9}{}", "a".repeat(LINE_SHOWN - 1), "b".repeat(10));
    let shown = shown(&line);
    assert_eq!(shown.len(), LINE_SHOWN - 1);
    assert!(line.starts_with(shown));
}

#[test]
fn grep_leaves_out_a_file_that_is_not_text() {
    let (mut kit, source, card) = seeing(&[("a.txt", "hit\n")]);
    kit.files
        .put("/work/b.bin", &[0xff, 0xfe, b'h', b'i', b't']);
    source
        .held()
        .lock()
        .expect("the lock")
        .seen
        .push(PathBuf::from("b.bin"));
    let (found, _) = lines_of(kit.ask(card, search("hit")));
    assert_eq!(found, vec!["a.txt:1:hit"]);
}

#[test]
fn a_look_outside_the_working_folder_is_refused() {
    let (mut kit, _source, card) = seeing(&[]);
    let outcome = kit.ask(
        card,
        Question::ListDir {
            path: String::from("../etc"),
        },
    );
    assert!(
        matches!(
            outcome,
            Outcome::Failed {
                error: HostError::Outside,
                ..
            }
        ),
        "{outcome:?}"
    );
}

#[test]
fn a_look_with_no_grant_to_read_is_refused() {
    let (mut kit, _source, card) = working();
    let outcome = kit.ask(card, search("x"));
    assert!(
        matches!(
            outcome,
            Outcome::Failed {
                error: HostError::Never,
                ..
            }
        ),
        "{outcome:?}"
    );
}

#[test]
fn the_three_tools_are_checked_as_file_steps_and_need_no_path() {
    let (mut kit, _source, card) = working();
    ["ls", "find", "grep"].into_iter().for_each(|tool| {
        assert_eq!(
            kit.permit(card, tool, json!({})),
            Outcome::Allowed,
            "{tool}"
        );
    });
    assert!(matches!(
        kit.permit(card, "ls", json!({ "path": "../outside" })),
        Outcome::Refused { .. }
    ));
}
