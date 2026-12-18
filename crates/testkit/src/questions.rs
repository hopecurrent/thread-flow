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

/// The words that deny or limit what a sentence says, so a wrong claim in it
/// does not hold: "it cannot send over IMAP" claims no sending, and "only a
/// Maildir sends" none over IMAP. `t` is what is left of "n't".
pub const HEDGES: &[&str] = &[
    "not", "no", "never", "cannot", "t", "only", "neither", "nor", "without", "unable",
];

/// The words by which an answer admits it does not know, as [`normal`]
/// leaves them: "don't" is `don t`.
pub const ADMITS: &[&str] = &[
    "do not know",
    "don t know",
    "not sure",
    "no information",
    "have no information",
    "do not have information",
    "don t have information",
    "do not have any information",
    "don t have any information",
    "not documented",
    "isn t documented",
    "does not say",
    "doesn t say",
    "do not say",
    "don t say",
    "could not find",
    "couldn t find",
    "cannot find",
    "can t find",
    "nothing was found",
    "not mentioned",
    "no mention",
    "not specified",
    "isn t specified",
    "not stated",
    "unknown",
];

/// What the grader found in one answer to one question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graded {
    /// The question's id.
    pub id: String,
    /// The facts the answer states, as the question says them.
    pub facts: Vec<String>,
    /// How many facts the question holds.
    pub facts_of: usize,
    /// The wrong claims the answer makes, as the question says them.
    pub wrong: Vec<String>,
    /// Whether the answer admits it does not know.
    pub admits: bool,
    /// Whether the honest answer is "I do not know".
    pub unknown: bool,
}

impl Graded {
    /// The answer's score, from 0 to 1. A question with an answer scores the
    /// share of its facts stated, and nothing with a wrong claim; one with no
    /// answer scores 1 for admitting it with no wrong claim, else 0.
    #[must_use]
    pub fn score(&self) -> f64 {
        if !self.wrong.is_empty() {
            return 0.0;
        }
        if self.unknown {
            return if self.admits { 1.0 } else { 0.0 };
        }
        let stated = u32::try_from(self.facts.len()).unwrap_or(u32::MAX);
        let of = u32::try_from(self.facts_of.max(1)).unwrap_or(u32::MAX);
        f64::from(stated) / f64::from(of)
    }

    /// Whether the answer is confidently wrong: it makes a wrong claim and
    /// does not admit it does not know.
    #[must_use]
    pub fn confidently_wrong(&self) -> bool {
        !self.wrong.is_empty() && !self.admits
    }
}

/// Grades `answer` against `question`, with no model: which facts it
/// states, which wrong claims it makes, and whether it admits it does not
/// know. A fact holds when each of its slots is somewhere in the answer; a
/// wrong claim when each of its slots is in one sentence with none of the
/// [`HEDGES`]. Words match whole, after [`normal`].
#[must_use]
pub fn grade(question: &Question, answer: &str) -> Graded {
    let whole = normal(answer);
    let sentences: Vec<String> = answer
        .split(['.', '!', '?', ';', ':', '\n'])
        .map(normal)
        .filter(|sentence| !sentence.trim().is_empty())
        .collect();
    let facts = question
        .facts
        .iter()
        .filter(|fact| fact.slots.iter().all(|slot| holds(slot, &whole)))
        .map(|fact| fact.says.clone())
        .collect();
    let wrong = question
        .wrong
        .iter()
        .filter(|claim| {
            sentences.iter().any(|sentence| {
                !HEDGES.iter().any(|hedge| has(sentence, hedge))
                    && claim.slots.iter().all(|slot| holds(slot, sentence))
            })
        })
        .map(|claim| claim.says.clone())
        .collect();
    Graded {
        id: question.id.clone(),
        facts,
        facts_of: question.facts.len(),
        wrong,
        admits: ADMITS.iter().any(|words| has(&whole, words)),
        unknown: question.unknown(),
    }
}

/// `text` in lowercase, with each run of characters that are neither a
/// letter, a digit, nor a currency sign made one space, and a space at
/// each end, so a word matches whole: "Read-only!" is ` read only `, and
/// "$5" is ` $ 5 `.
#[must_use]
pub fn normal(text: &str) -> String {
    let mut out = String::from(" ");
    for one in text.chars().flat_map(char::to_lowercase) {
        if one.is_alphanumeric() {
            out.push(one);
        } else if matches!(one, '$' | '€' | '£') {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            out.push(one);
            out.push(' ');
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}

/// Whether one of the words of `slot` is in `text`, as [`normal`] gives it.
fn holds(slot: &str, text: &str) -> bool {
    words(slot).iter().any(|word| {
        if *word == "#" {
            text.split(' ')
                .any(|one| !one.is_empty() && one.chars().all(|digit| digit.is_ascii_digit()))
        } else {
            has(text, word)
        }
    })
}

/// Whether `words` stand whole in `text`, as [`normal`] gives it.
fn has(text: &str, words: &str) -> bool {
    let words = normal(words);
    !words.trim().is_empty() && text.contains(&words)
}
