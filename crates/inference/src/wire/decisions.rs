// SPDX-License-Identifier: LicenseRef-Proprietary
//! OpenRouter's typed decisions, which answer questions with probabilities
//! instead of words. The endpoint is
//! alpha, so a call records what it sent and what came back.

use crate::call::{Answer, Answers, Call, Ending, QuestionKind, Shape, Turn, Usage};
use crate::failed::Failed;
use crate::profile::Profile;
use crate::wire::{Reply, Request};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The request one typed call makes of `profile`.
///
/// # Errors
///
/// [`Failed::Refused`] when the shape is not typed, which a caller cannot ask
/// of this endpoint.
pub fn request(profile: &Profile, call: &Call, key: Option<&str>) -> Result<Request, Failed> {
    let Shape::Typed { questions } = &call.shape else {
        return Err(Failed::Refused(String::from(
            "the decisions endpoint asks typed questions, and the call asks another shape",
        )));
    };
    let state = call
        .messages
        .iter()
        .map(crate::wire::chat::words)
        .collect::<Vec<String>>()
        .join("\n\n");
    let mut asked = serde_json::Map::new();
    for question in questions {
        let mut one = serde_json::Map::new();
        one.insert(String::from("type"), json!(question.kind));
        one.insert(String::from("instructions"), json!(question.instructions));
        if let Some(criteria) = &question.criteria {
            one.insert(String::from("criteria"), criteria.clone());
        }
        asked.insert(question.name.clone(), Value::Object(one));
    }
    let mut body = json!({
        "model": call.model.model,
        "state": state,
        "questions": asked,
    });
    // The serving preferences, as chat completions writes them: zero data
    // retention among them, since a judgment says something of the person's
    // that no provider should keep.
    if profile.quirks.preferences
        && let Some(serving) = super::serving(call)
    {
        body["provider"] = serving;
    }
    let mut headers = vec![(
        String::from("content-type"),
        String::from("application/json"),
    )];
    if let Some(key) = key {
        headers.push((String::from("authorization"), format!("Bearer {key}")));
    }
    Ok(Request {
        url: format!("{}/decisions", profile.base_url.trim_end_matches('/')),
        headers,
        body: body.to_string(),
    })
}

/// The turn a decisions reply holds.
///
/// # Errors
///
/// [`Failed::Refused`] when the reply holds no answers, or names a kind this
/// crate does not know.
pub fn read(reply: Reply) -> Result<Turn, Failed> {
    if !(200..300).contains(&reply.status) {
        return Err(crate::wire::chat::failure(&reply));
    }
    let body: Value = serde_json::from_str(&reply.body)
        .map_err(|err| Failed::Refused(format!("the reply is not JSON: {err}")))?;
    let answers = body
        .get("answers")
        .and_then(Value::as_object)
        .ok_or_else(|| Failed::Refused(String::from("the reply holds no answers")))?;
    let mut typed: Answers = BTreeMap::new();
    for (name, answer) in answers {
        typed.insert(name.clone(), one(answer)?);
    }
    Ok(Turn {
        text: None,
        thought: None,
        tool_calls: Vec::new(),
        json: None,
        typed: Some(typed),
        usage: usage(&body),
        // A decision model speaks in one turn and no more.
        ended: Ending::Stop,
    })
}

/// One answer, by the type the reply states.
fn one(answer: &Value) -> Result<Answer, Failed> {
    let kind = answer
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| Failed::Refused(String::from("an answer states no type")))?;
    let mut got = Answer {
        confidence: answer.get("confidence").and_then(Value::as_f64),
        probabilities: probabilities(answer),
        ..Answer::default()
    };
    match kind {
        "noul" => {
            got.noul =
                Some(answer.get("noul").and_then(Value::as_f64).ok_or_else(|| {
                    Failed::Refused(String::from("a noul answer holds no number"))
                })?);
        }
        "choice" => {
            got.choice = Some(
                answer
                    .get("choice")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Failed::Refused(String::from("a choice answer names none")))?
                    .to_owned(),
            );
        }
        "score" => {
            got.score =
                Some(answer.get("score").and_then(Value::as_f64).ok_or_else(|| {
                    Failed::Refused(String::from("a score answer holds no number"))
                })?);
        }
        other => {
            return Err(Failed::Refused(format!(
                "the answer's type {other} is not one this crate knows"
            )));
        }
    }
    Ok(got)
}

/// The chance of each answer, by name or by step.
fn probabilities(answer: &Value) -> BTreeMap<String, f64> {
    answer
        .get("probabilities")
        .and_then(Value::as_object)
        .map(|each| {
            each.iter()
                .filter_map(|(name, chance)| Some((name.clone(), chance.as_f64()?)))
                .collect()
        })
        .unwrap_or_default()
}

/// What the reply says it used, in the names this endpoint uses.
fn usage(body: &Value) -> Usage {
    let usage = body.get("usage").cloned().unwrap_or(Value::Null);
    let number = |at: &str| usage.get(at).and_then(Value::as_u64).unwrap_or(0);
    let cached = usage
        .get("input_tokens_details")
        .and_then(|details| details.get("cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    super::usage(
        body,
        &usage,
        number("input_tokens"),
        cached,
        number("output_tokens"),
        "output_tokens_details",
    )
}

/// The kind of question, as the wire writes it. Kept here so a mismatch
/// between this crate's names and the wire's fails to compile.
#[must_use]
pub fn wire_kind(kind: QuestionKind) -> &'static str {
    match kind {
        QuestionKind::Noul => "noul",
        QuestionKind::Choice => "choice",
        QuestionKind::Score => "score",
    }
}
