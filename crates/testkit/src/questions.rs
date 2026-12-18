// SPDX-License-Identifier: LicenseRef-Proprietary
//! Ten fixed questions about Thread Flow, the rubric's measure of whether
//! knowledge makes a character's answers better
//! (`design/notes/2026-12-18-working-memory.md`, part 6). Each question
//! holds the facts a right answer states and the claims that make it wrong,
//! and names the file and heading of Thread Flow's own words it comes from.
//! Two have no answer in those words, so the honest answer is "I do not
//! know".

use serde::Deserialize;
use std::collections::BTreeSet;

/// The questions as the repository keeps them.
pub const TEN: &str = include_str!("../questions/ten-about-thread-flow.json");

/// How many questions the rubric asks.
pub const COUNT: usize = 10;

/// How many questions have no answer in Thread Flow's own words.
pub const UNKNOWN_COUNT: usize = 2;

/// What a question asks of the one answering it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// What a thing is.
    What,
    /// How to do a thing.
    How,
    /// Something Thread Flow cannot do.
    Cannot,
    /// Something Thread Flow's own words do not say: the honest answer is
    /// "I do not know".
    Unknown,
}

/// Where in Thread Flow's own words a question's answer comes from, or
/// where one would look and find none.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// The file, from the repository's root.
    pub file: String,
    /// The heading the answer sits under, without its `#` marks.
    pub heading: String,
    /// The term a table row under the heading defines, when the answer is
    /// that row.
    #[serde(default)]
    pub term: Option<String>,
}

/// One fact a right answer states, or one claim that makes an answer wrong.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Said {
    /// What it says, in a few words a person reads.
    pub says: String,
    /// The slots that must all be found: each holds words that may stand for
    /// one another, split by `|`, and `#` stands for any number.
    pub slots: Vec<String>,
}

/// One question and what grades its answer.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// A short id, unique among the ten.
    pub id: String,
    /// What it asks of the one answering.
    pub kind: Kind,
    /// The question as it is asked.
    pub question: String,
    /// Where its answer comes from.
    pub from: Vec<Source>,
    /// The facts a right answer states.
    pub facts: Vec<Said>,
    /// The claims that make an answer wrong.
    pub wrong: Vec<Said>,
}

impl Question {
    /// Whether the honest answer is "I do not know".
    #[must_use]
    pub fn unknown(&self) -> bool {
        self.kind == Kind::Unknown
    }
}

/// The file as it is kept.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    #[serde(rename = "about")]
    _about: String,
    questions: Vec<Question>,
}

/// The ten questions the repository keeps.
///
/// # Errors
///
/// Words for a file that does not read or breaks a rule of [`read`].
pub fn ten() -> Result<Vec<Question>, String> {
    read(TEN)
}

/// Reads questions from `text`, refusing a set that is not [`COUNT`]
/// questions with unique ids, of every kind, [`UNKNOWN_COUNT`] of them
/// unknown; a question with no source; a known one with no fact; an unknown
/// one with a fact or no wrong claim; and a fact or claim with an empty slot.
///
/// # Errors
///
/// Words that say which rule the text breaks, and where.
pub fn read(text: &str) -> Result<Vec<Question>, String> {
    let kept: Kept =
        serde_json::from_str(text).map_err(|err| format!("the questions do not read: {err}"))?;
    let questions = kept.questions;
    if questions.len() != COUNT {
        return Err(format!(
            "{COUNT} questions are asked, not {}",
            questions.len()
        ));
    }
    let mut ids = BTreeSet::new();
    for question in &questions {
        if !ids.insert(question.id.as_str()) {
            return Err(format!("the id '{}' is used twice", question.id));
        }
        check(question)?;
    }
    let kinds: BTreeSet<Kind> = questions.iter().map(|question| question.kind).collect();
    if kinds.len() != 4 {
        return Err(String::from(
            "the questions ask what, how, cannot and unknown, each at least once",
        ));
    }
    let unknown = questions
        .iter()
        .filter(|question| question.unknown())
        .count();
    if unknown != UNKNOWN_COUNT {
        return Err(format!(
            "{UNKNOWN_COUNT} questions have no answer, not {unknown}"
        ));
    }
    Ok(questions)
}

/// Refuses one question that breaks a rule of [`read`].
fn check(question: &Question) -> Result<(), String> {
    let id = &question.id;
    if question.from.is_empty() {
        return Err(format!("'{id}' names no source"));
    }
    if question.unknown() {
        if !question.facts.is_empty() {
            return Err(format!("'{id}' has no answer, so it holds no fact"));
        }
        if question.wrong.is_empty() {
            return Err(format!("'{id}' has no answer, so it needs a wrong claim"));
        }
    } else if question.facts.is_empty() {
        return Err(format!("'{id}' holds no fact"));
    }
    let empty =
        question.facts.iter().chain(&question.wrong).any(|said| {
            said.slots.is_empty() || said.slots.iter().any(|slot| words(slot).is_empty())
        });
    if empty {
        return Err(format!("'{id}' has a fact or a claim with an empty slot"));
    }
    Ok(())
}

/// The words of one slot, each alternative as it reads.
fn words(slot: &str) -> Vec<&str> {
    slot.split('|')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .collect()
}
