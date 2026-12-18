// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The rubric's ten questions about Thread Flow
//! (`design/notes/2026-12-18-working-memory.md`, part 6): they read, they
//! mix what a thing is, how to do it, what Thread Flow cannot do and what
//! its words do not say, and each names a heading its file still has.

use std::path::Path;
use thread_flow_testkit::questions::{COUNT, Kind, Question, read, ten};

/// The repository's root, where each source's file is named from.
fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// The questions' file with `edit` applied to its text.
fn edited(edit: impl Fn(&str) -> String) -> Result<Vec<Question>, String> {
    read(&edit(thread_flow_testkit::questions::TEN))
}

#[test]
fn the_ten_read_and_mix_every_kind() {
    let questions = ten().expect("the questions read");
    let count = |kind: Kind| {
        questions
            .iter()
            .filter(|question| question.kind == kind)
            .count()
    };

    assert_eq!(
        (
            questions.len(),
            count(Kind::What),
            count(Kind::How),
            count(Kind::Cannot),
            count(Kind::Unknown)
        ),
        (COUNT, 3, 3, 2, 2)
    );
}

/// A source names a heading its file has, and a term the table under it
/// defines: a guide that moves on is caught here, not by a grader that
/// quietly scores against words no longer there.
#[test]
fn each_source_names_a_heading_and_term_its_file_has() {
    let mut missing = Vec::new();
    for question in ten().expect("the questions read") {
        for source in &question.from {
            let text = std::fs::read_to_string(root().join(&source.file))
                .unwrap_or_else(|err| panic!("{}: {err}", source.file));
            let headed = text.lines().any(|line| {
                line.starts_with('#') && line.trim_start_matches('#').trim() == source.heading
            });
            let termed = source.term.as_ref().is_none_or(|term| {
                text.lines()
                    .any(|line| line.starts_with(&format!("| {term} |")))
            });
            if !headed || !termed {
                missing.push(format!("{}: {}", question.id, source.file));
            }
        }
    }
    assert_eq!(missing, Vec::<String>::new());
}

#[test]
fn a_set_that_breaks_a_rule_is_refused_with_the_rule() {
    let refused = [
        edited(|text| text.replacen("\"id\": \"weave\"", "\"id\": \"card\"", 1)),
        edited(|text| text.replacen("\"kind\": \"unknown\"", "\"kind\": \"what\"", 1)),
        edited(|text| text.replacen("\"slots\": [\"recipe\"]", "\"slots\": [\"|\"]", 1)),
        edited(|text| text.replacen("\"kind\": \"cannot\"", "\"kind\": \"wat\"", 1))
            .map_err(|why| why.starts_with("the questions do not read").to_string()),
    ];

    assert_eq!(
        refused,
        [
            Err(String::from("the id 'card' is used twice")),
            Err(String::from("'price' holds no fact")),
            Err(String::from(
                "'weave' has a fact or a claim with an empty slot"
            )),
            Err(String::from("true")),
        ]
    );
}
