// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `RUN-thread-flow`: every run is told what Thread Flow is, in a few plain
//! sentences, and each word it uses keeps the meaning the glossary gives it,
//! so the two cannot drift.

mod common;

use thread_flow_protocol::{DoerChoice, Intent};
use thread_flow_service::context;
use thread_flow_service::runs::{explain_id, run_id};

/// The glossary, read at build time.
const GLOSSARY: &str = include_str!("../../../design/glossary.md");

/// The meaning the glossary gives `word`.
fn meaning(word: &str) -> &'static str {
    let row = format!("| {word} | ");
    GLOSSARY
        .lines()
        .find_map(|line| line.strip_prefix(row.as_str()))
        .unwrap_or_else(|| panic!("the glossary defines {word}"))
}

/// Each word the text uses, the words of the text that say it, and the
/// words its meaning in the glossary holds.
const HELD: [(&str, &str, &[&str]); 5] = [
    (
        "person",
        "helps one person with their work",
        &["the one human", "work"],
    ),
    (
        "card",
        "Each piece of work is a card",
        &["one piece of work"],
    ),
    ("character", "a character does it", &["acts for a person"]),
    (
        "weave",
        "A weave is a shared recipe for a kind of work",
        &["a shared recipe for a kind of work"],
    ),
    (
        "approval",
        "The person decides; a character proposes",
        &["the person's yes", "proposed"],
    ),
];

#[test]
fn each_word_keeps_the_meaning_the_glossary_gives_it() {
    for (word, said, held) in HELD {
        assert!(context::THREAD_FLOW.contains(said), "{said}");
        let meaning = meaning(word);
        for one in held {
            assert!(meaning.contains(one), "{word}: {one} in {meaning}");
        }
    }
}

#[test]
fn what_thread_flow_is_takes_under_seventy_words() {
    let words = context::THREAD_FLOW.split_whitespace().count();
    assert!(words < 70, "{words}");
}

#[test]
fn a_doer_is_told_it_once_after_what_it_is() {
    let mut kit = common::kit_up();
    let card = kit.new_card("book the hall", DoerChoice::Character, &[]);
    let system = kit.system_of(&run_id(card));
    assert_eq!(system.matches(context::THREAD_FLOW).count(), 1, "{system}");
    let about = system.find("You are").expect("about itself");
    let here = system.find(context::THREAD_FLOW).expect("thread flow");
    assert!(about < here, "{system}");
}

#[test]
fn an_explanation_is_told_it_too() {
    let mut kit = common::kit_up();
    let card = kit.new_card("Plan the gathering", DoerChoice::Person, &[]);
    kit.intent(Intent::Explain { card });
    let system = kit.system_of(&explain_id(card));
    assert!(system.contains(context::THREAD_FLOW), "{system}");
}
