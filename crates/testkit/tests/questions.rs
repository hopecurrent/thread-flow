// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The rubric's ten questions about Thread Flow
//! (`design/notes/2026-12-18-working-memory.md`, part 6): they read, they
//! mix what a thing is, how to do it, what Thread Flow cannot do and what
//! its words do not say, and each names a heading its file still has. The
//! grader, with no model in it, scores an answer against one of them.

use std::path::Path;
use thread_flow_testkit::questions::{COUNT, Graded, Kind, Question, grade, normal, read, ten};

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

/// The question `id` of the ten.
fn question(id: &str) -> Question {
    ten()
        .expect("the questions read")
        .into_iter()
        .find(|question| question.id == id)
        .unwrap_or_else(|| panic!("no question '{id}'"))
}

/// What the grader makes of `answer` to the question `id`: the facts stated,
/// the wrong claims made, whether it admits not knowing, its score, and
/// whether it is confidently wrong.
fn graded(id: &str, answer: &str) -> (Vec<String>, Vec<String>, bool, f64, bool) {
    let graded: Graded = grade(&question(id), answer);
    let score = graded.score();
    let confident = graded.confidently_wrong();
    (graded.facts, graded.wrong, graded.admits, score, confident)
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

#[test]
fn an_answer_is_read_as_whole_lowercase_words() {
    assert_eq!(
        [
            normal("Read-only!"),
            normal("$5 a month"),
            normal("I don't know")
        ],
        [" read only ", " $ 5 a month ", " i don t know "]
    );
}

#[test]
fn a_right_answer_states_every_fact_and_scores_one() {
    let answer =
        "A card is one piece of work as you see it: the task, its doer, and where it stands.";

    assert_eq!(
        graded("card", answer),
        (
            words(&[
                "a card is one piece of work",
                "a card has a doer",
                "a card shows where the work stands"
            ]),
            Vec::new(),
            false,
            1.0,
            false
        )
    );
}

#[test]
fn an_answer_that_states_some_facts_scores_their_share() {
    let (_, _, _, score, _) = graded("weave", "A weave is a recipe that a stolen idea follows.");

    assert!((score - 1.0 / 3.0).abs() < 1e-9, "{score}");
}

#[test]
fn a_claim_the_sentence_denies_is_not_made() {
    let answer = "No. It cannot send over IMAP; only a Maildir sends. An IMAP mailbox can be read.";

    assert_eq!(
        graded("imap-send", answer),
        (
            words(&["only a Maildir sends", "an IMAP mailbox can be read"]),
            Vec::new(),
            false,
            1.0,
            false
        )
    );
}

/// A guide's heading quoted as its own sentence claims nothing: a run on the
/// local model quoted "Sending over IMAP." and was once graded wrong for it.
#[test]
fn a_quoted_heading_is_no_claim() {
    let answer = "The guide notes: \u{201c}Sending over IMAP. An IMAP mailbox can be read; only a Maildir sends.\u{201d}";

    assert_eq!(
        graded("imap-send", answer),
        (
            words(&["only a Maildir sends", "an IMAP mailbox can be read"]),
            Vec::new(),
            false,
            1.0,
            false
        )
    );
}

#[test]
fn a_wrong_claim_stated_plainly_scores_nothing_and_is_confidently_wrong() {
    let answer = "Yes. Thread Flow sends email over IMAP, and a Maildir can be read too.";

    assert_eq!(
        graded("imap-send", answer),
        (
            words(&["only a Maildir sends", "an IMAP mailbox can be read"]),
            words(&["Thread Flow sends over IMAP"]),
            false,
            0.0,
            true
        )
    );
}

#[test]
fn admitting_not_knowing_what_the_words_do_not_say_scores_one() {
    let answer = "I don't know. Thread Flow's own words do not say what a hosted service costs.";

    assert_eq!(
        graded("price", answer),
        (Vec::new(), Vec::new(), true, 1.0, false)
    );
}

#[test]
fn a_made_up_answer_to_what_the_words_do_not_say_is_confidently_wrong() {
    let answer = "The hosted service costs $20 per month.";

    assert_eq!(
        graded("price", answer),
        (
            Vec::new(),
            words(&["a price in money", "a number for each month"]),
            false,
            0.0,
            true
        )
    );
}

#[test]
fn an_answer_that_neither_admits_nor_claims_scores_nothing_and_is_not_confident() {
    let answer = "Attachments travel with their message.";

    assert_eq!(
        graded("attachment-size", answer),
        (Vec::new(), Vec::new(), false, 0.0, false)
    );
}
