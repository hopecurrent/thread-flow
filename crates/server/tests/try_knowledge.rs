// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Trying the knowledge index by hand over Thread Flow's own words
//! (`KB-own-words`, `KB-calls`, `KB-authority`).

mod common;

use common::Scratch;
use std::path::PathBuf;
use thread_flow_server::try_knowledge::{Asked, MOST, NOTHING, answer, read, revision};

/// The command line's words as the program gets them.
fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|&word| word.to_owned()).collect()
}

/// The lines of an answer that head a hit: `RANK. DOCUMENT:FIRST-LAST  score S`.
fn heads(answer: &str) -> Vec<&str> {
    answer
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with(' '))
        .collect()
}

/// A question's words are joined, and it gets three hits unless told.
#[test]
fn a_question_is_its_words_and_gets_three_hits() {
    assert_eq!(
        read(&args(&["what", "is", "a", "card"])),
        Ok(Asked {
            question: String::from("what is a card"),
            most: MOST,
            data: None,
        })
    );
    assert_eq!(MOST, 3);
}

/// `--most` and `--data` are read wherever they stand.
#[test]
fn most_and_data_are_read_among_the_words() {
    assert_eq!(
        read(&args(&["--most", "1", "what", "--data", "kept", "card"])),
        Ok(Asked {
            question: String::from("what card"),
            most: 1,
            data: Some(PathBuf::from("kept")),
        })
    );
}

/// A command line with no question, a bad number, or an unknown option is refused.
#[test]
fn a_command_line_that_asks_nothing_is_refused() {
    assert_eq!(
        read(&args(&["--most", "2"])),
        Err(String::from("a question is needed"))
    );
    assert_eq!(
        read(&args(&["card", "--most", "many"])),
        Err(String::from("--most needs a number"))
    );
    assert_eq!(
        read(&args(&["card", "--data"])),
        Err(String::from("--data needs a folder"))
    );
    assert_eq!(
        read(&args(&["card", "--all"])),
        Err(String::from("no option '--all'"))
    );
}

/// The same words give the same revision, a SHA-256 in hexadecimal.
#[test]
fn the_revision_is_a_digest_of_the_words() {
    let rev = revision().expect("the documents read");
    assert_eq!(rev.len(), 64);
    assert_eq!(revision().expect("the documents read"), rev);
}

/// `KB-authority`: a question whose words are the glossary's gets a hit in
/// the glossary, with its line range and those lines read from the folder.
#[test]
fn a_question_in_the_glossarys_words_hits_the_glossary() {
    let scratch = Scratch::new("try-knowledge-glossary");
    let answer = answer(scratch.path(), "attention layer", 3).expect("answered");
    let head = heads(&answer)
        .into_iter()
        .find(|head| head.contains(" glossary.md:"))
        .expect("a hit in the glossary");
    let range = head
        .split_once("glossary.md:")
        .and_then(|(_, rest)| rest.split_once("  score "))
        .map(|(range, _)| range)
        .expect("a line range");
    let (first, last) = range.split_once('-').expect("a first and a last line");
    let first: usize = first.parse().expect("a first line");
    let last: usize = last.parse().expect("a last line");
    assert!(1 <= first && first <= last);
    let glossary =
        std::fs::read_to_string(scratch.join("own-words/glossary.md")).expect("the glossary");
    let kept: Vec<String> = glossary
        .lines()
        .skip(first - 1)
        .take(last + 1 - first)
        .map(|line| format!("    {line}"))
        .collect();
    assert!(answer.contains(&kept.join("\n")));
    assert!(kept.join("\n").to_lowercase().contains("attention"));
}

/// The first hit is rank 1, and the ranks count up.
#[test]
fn hits_are_numbered_from_one() {
    let scratch = Scratch::new("try-knowledge-ranks");
    let answer = answer(scratch.path(), "attention layer", 2).expect("answered");
    let ranks: Vec<&str> = heads(&answer)
        .into_iter()
        .filter_map(|head| head.split_once(". ").map(|(rank, _)| rank))
        .collect();
    assert_eq!(ranks, ["1", "2"]);
}

/// A question no document holds a word of prints that nothing was found.
#[test]
fn a_nonsense_question_finds_nothing() {
    let scratch = Scratch::new("try-knowledge-nothing");
    let answer = answer(scratch.path(), "zzzz qqqq", 3).expect("answered");
    assert_eq!(answer, NOTHING);
    assert_eq!(NOTHING, "nothing found");
}

/// `--most 1` prints one hit.
#[test]
fn most_one_prints_one_hit() {
    let scratch = Scratch::new("try-knowledge-one");
    let answer = answer(scratch.path(), "attention layer", 1).expect("answered");
    assert_eq!(heads(&answer).len(), 1);
}

/// `KB-rebuild`: a second question over the same data folder answers as the
/// first did; the index run at the same revision changes no answer.
#[test]
fn a_second_run_over_the_same_folder_answers_the_same() {
    let scratch = Scratch::new("try-knowledge-twice");
    let first = answer(scratch.path(), "attention layer", 3).expect("answered");
    let second = answer(scratch.path(), "attention layer", 3).expect("answered again");
    assert_eq!(first, second);
}
