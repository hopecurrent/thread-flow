// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the small model is told and what its reply may be (`WALK-prompt`,
//! `WALK-job-prompt`, `WALK-reply`). The model reads one answer for one
//! fact, or one statement for the job it asks for; it is told nothing else,
//! and what it says is data this crate checks.

use crate::find::Found;
use crate::form::{Fact, Form};
use crate::job::Job;
use serde_json::Value;

/// The kept prompt for reading an answer: the model's whole instruction,
/// the same for every fact.
pub const PROMPT: &str = include_str!("prompt.txt");

/// The kept prompt for choosing a job, the same for every statement.
pub const JOB_PROMPT: &str = include_str!("job-prompt.txt");

/// The most bytes of the model's sentence a person is shown.
pub const SAY_MOST: usize = 200;

/// `lines`, numbered from 1, one a line.
fn numbered(lines: impl Iterator<Item = String>) -> String {
    lines
        .enumerate()
        .map(|(at, line)| format!("{}. {line}\n", at + 1))
        .collect()
}

/// What the model is handed beside the prompt: the one fact, its fixed
/// question, its form in one sentence, the choices code lists when the form
/// has any, and the person's answer. `found` is what code found for a path.
#[must_use]
pub fn asking(fact: &Fact, found: &Found, answer: &str) -> String {
    let (form, choices) = match &fact.form {
        Form::OneOf { choices } => (
            String::from("exactly one of the choices"),
            format!("Choices:\n{}", numbered(choices.iter().cloned())),
        ),
        form if !form.path() => (form.sentence(), String::new()),
        form if found.paths.is_empty() => (
            form.sentence(),
            String::from("Choices: none was found on this device.\n"),
        ),
        form => (
            form.sentence(),
            format!(
                "Choices:\n{}{}",
                numbered(found.paths.iter().cloned()),
                if found.more {
                    "More were found than are listed.\n"
                } else {
                    ""
                }
            ),
        ),
    };
    format!(
        "Fact: {}\nQuestion asked: {}\nForm: {form}\n{choices}The person's answer:\n{answer}",
        fact.name, fact.question
    )
}

/// What the model is handed beside the job prompt: each job's name and what
/// it is for, and the person's words.
#[must_use]
pub fn choosing(jobs: &[Job], words: &str) -> String {
    format!(
        "Jobs:\n{}The person's words:\n{words}",
        numbered(
            jobs.iter()
                .map(|job| format!("{}: {}", job.name, job.purpose))
        )
    )
}

/// What the model's reply says, once read.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// A value, not yet checked.
    Value(Value),
    /// No value, and the model's one sentence to the person when it gave one
    /// that may be shown.
    Missing(Option<String>),
    /// Not the one JSON object asked for.
    Unreadable,
}

/// Reads the model's reply: exactly one JSON object holding `key`, and `say`
/// beside a null, and no other key.
#[must_use]
pub fn reply(text: &str, key: &str) -> Reply {
    let Ok(Value::Object(reply)) = serde_json::from_str::<Value>(text.trim()) else {
        return Reply::Unreadable;
    };
    if reply.keys().any(|held| held != key && held != "say") {
        return Reply::Unreadable;
    }
    match reply.get(key) {
        None => Reply::Unreadable,
        Some(Value::Null) => Reply::Missing(
            reply
                .get("say")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|say| {
                    !say.is_empty() && say.len() <= SAY_MOST && !say.chars().any(char::is_control)
                })
                .map(str::to_owned),
        ),
        Some(value) => Reply::Value(value.clone()),
    }
}
