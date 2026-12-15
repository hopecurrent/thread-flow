// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the small model is told and what its reply may be (`WALK-prompt`,
//! `WALK-reply`). The model reads one answer for one fact; it is told
//! nothing else, and what it says is data this crate checks.

use crate::form::Fact;
use serde_json::Value;

/// The kept prompt: the model's whole instruction, the same for every fact.
pub const PROMPT: &str = include_str!("prompt.txt");

/// The most bytes of the model's sentence a person is shown.
pub const SAY_MOST: usize = 200;

/// What the model is handed beside the prompt: the one fact, its fixed
/// question, its form in one sentence, and the person's answer.
#[must_use]
pub fn asking(fact: &Fact, answer: &str) -> String {
    format!(
        "Fact: {}\nQuestion asked: {}\nForm: {}\nThe person's answer:\n{answer}",
        fact.name,
        fact.question,
        fact.form.sentence()
    )
}

/// What the model's reply says, once read.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// A value, not yet checked against the form.
    Value(Value),
    /// No value, and the model's one sentence to the person when it gave one
    /// that may be shown.
    Missing(Option<String>),
    /// Not the one JSON object asked for.
    Unreadable,
}

/// Reads the model's reply: exactly one JSON object holding `value`, and
/// `say` beside a null value, and no other key.
#[must_use]
pub fn reply(text: &str) -> Reply {
    let Ok(Value::Object(reply)) = serde_json::from_str::<Value>(text.trim()) else {
        return Reply::Unreadable;
    };
    if reply.keys().any(|key| key != "value" && key != "say") {
        return Reply::Unreadable;
    }
    match reply.get("value") {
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
