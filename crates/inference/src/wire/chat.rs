// SPDX-License-Identifier: LicenseRef-Proprietary
//! OpenAI's chat completions, the wire most hosts speak.
//! The adapter reads a host's profile and states only what that profile
//! allows.

use crate::call::{Call, Ending, Message, Part, Role, Shape, ToolCall, Turn, Usage};
use crate::failed::Failed;
use crate::profile::Profile;
use crate::wire::{Reply, Request};
use serde_json::{Value, json};
use std::time::Duration;

/// The request one call makes of `profile`, and the key that goes with it.
///
/// # Errors
///
/// [`Failed::Refused`] when the profile takes no such shape.
pub(crate) fn request(
    profile: &Profile,
    call: &Call,
    key: Option<&str>,
) -> Result<Request, Failed> {
    let mut body = json!({
        "model": call.model.model,
        "messages": call.messages.iter().map(message).collect::<Vec<Value>>(),
        "stream": false,
    });
    let object = body
        .as_object_mut()
        .ok_or_else(|| Failed::Fatal(String::from("a request is an object")))?;
    if !call.tools.is_empty() {
        object.insert(
            String::from("tools"),
            Value::Array(call.tools.iter().map(tool).collect()),
        );
    }
    match &call.shape {
        Shape::Text => {}
        Shape::Json { schema } if profile.quirks.json_schema => {
            object.insert(
                String::from("response_format"),
                json!({"type": "json_schema",
                           "json_schema": {"name": "answer", "schema": schema, "strict": true}}),
            );
        }
        Shape::Json { .. } => {
            return Err(Failed::Refused(format!(
                "the profile {} takes no schema for an answer",
                profile.name
            )));
        }
        Shape::Object => {
            object.insert(
                String::from("response_format"),
                json!({"type": "json_object"}),
            );
        }
        Shape::Typed { .. } => {
            return Err(Failed::Refused(format!(
                "the profile {} takes no typed questions",
                profile.name
            )));
        }
    }
    if profile.quirks.temperature
        && let Some(temperature) = call.sampling.temperature
    {
        object.insert(String::from("temperature"), json!(temperature));
    }
    if let Some(max) = call.sampling.max_tokens {
        object.insert(String::from("max_tokens"), json!(max));
    }
    if !call.sampling.stop.is_empty() {
        object.insert(String::from("stop"), json!(call.sampling.stop));
    }
    // OpenRouter's `reasoning` object; no profile states whether its host
    // takes one, so a caller states it only for a host that does.
    if let Some(effort) = call.sampling.reasoning {
        object.insert(String::from("reasoning"), json!({"effort": effort}));
    }
    if profile.quirks.preferences
        && let Some(serving) = super::serving(call)
    {
        object.insert(String::from("provider"), serving);
    }
    if let Some(keep_alive) = &profile.keep_alive {
        object.insert(String::from("keep_alive"), json!(keep_alive));
    }
    let mut headers = vec![(
        String::from("content-type"),
        String::from("application/json"),
    )];
    if let Some(key) = key {
        headers.push((String::from("authorization"), format!("Bearer {key}")));
    }
    Ok(Request {
        url: format!(
            "{}/chat/completions",
            profile.base_url.trim_end_matches('/')
        ),
        headers,
        body: body.to_string(),
    })
}

/// The words one message carries, with its results' text and its calls left
/// out, for a host that takes one state rather than messages.
#[must_use]
pub fn words(message: &Message) -> String {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Text { text } => Some(text.as_str()),
            Part::Result { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect::<Vec<&str>>()
        .join("\n")
}

/// One message, as the wire writes it.
fn message(message: &Message) -> Value {
    let text = message
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<&str>>()
        .join("");
    let calls: Vec<Value> = message
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Call(call) => Some(json!({
                "id": call.id,
                "type": "function",
                "function": {"name": call.name, "arguments": call.arguments.to_string()},
            })),
            _ => None,
        })
        .collect();
    let results: Vec<&Part> = message
        .parts
        .iter()
        .filter(|part| matches!(part, Part::Result { .. }))
        .collect();
    if let Some(Part::Result { call, content, .. }) = results.first() {
        return json!({"role": "tool", "tool_call_id": call, "content": content});
    }
    match message.role {
        Role::System => json!({"role": "system", "content": text}),
        Role::Person => json!({"role": "user", "content": text}),
        Role::Model if calls.is_empty() => json!({"role": "assistant", "content": text}),
        Role::Model => json!({"role": "assistant", "content": text, "tool_calls": calls}),
        Role::Tool => json!({"role": "user", "content": text}),
    }
}

/// One tool, as the wire writes it.
fn tool(tool: &crate::call::ToolDef) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": tool.name,
            "description": tool.purpose,
            "parameters": tool.arguments,
        },
    })
}

/// The turn a chat reply holds, when it holds one.
pub(crate) fn read(reply: Reply, shape: &Shape) -> Result<Turn, Failed> {
    if !(200..300).contains(&reply.status) {
        return Err(failure(&reply));
    }
    let body: Value = serde_json::from_str(&reply.body)
        .map_err(|err| Failed::Refused(format!("the reply is not JSON: {err}")))?;
    let choice = body.get("choices").and_then(|choices| choices.get(0));
    // A host that gave 200 before it met a fault names the fault in the
    // body: its code is the status the reply should have had.
    let fault = body
        .get("error")
        .or_else(|| choice.and_then(|choice| choice.get("error")));
    if let Some(status) = fault
        .and_then(|fault| fault.get("code"))
        .and_then(Value::as_u64)
        .and_then(|code| u16::try_from(code).ok())
    {
        return Err(failure(&Reply { status, ..reply }));
    }
    let choice =
        choice.ok_or_else(|| Failed::Refused(String::from("the reply holds no answer")))?;
    let message = choice.get("message").cloned().unwrap_or(Value::Null);
    let text = message
        .get("content")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let tool_calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .map(|calls| calls.iter().filter_map(tool_call).collect())
        .unwrap_or_default();
    let ended = match choice.get("finish_reason").and_then(Value::as_str) {
        Some("length") => Ending::Length,
        Some("tool_calls") => Ending::Tool,
        _ => Ending::Stop,
    };
    let json = match shape {
        Shape::Text | Shape::Object | Shape::Typed { .. } => None,
        Shape::Json { .. } => text
            .as_deref()
            .and_then(|said| serde_json::from_str(said).ok()),
    };
    Ok(Turn {
        text,
        thought: None,
        tool_calls,
        json,
        typed: None,
        usage: usage(&body),
        ended,
    })
}

/// One tool call the model asked for.
fn tool_call(call: &Value) -> Option<ToolCall> {
    let function = call.get("function")?;
    let arguments = function.get("arguments")?;
    let arguments = match arguments {
        Value::String(text) => serde_json::from_str(text).ok()?,
        other => other.clone(),
    };
    Some(ToolCall {
        id: call.get("id")?.as_str()?.to_owned(),
        name: function.get("name")?.as_str()?.to_owned(),
        arguments,
    })
}

/// What the reply says it used, and no guess.
fn usage(body: &Value) -> Usage {
    let usage = body.get("usage").cloned().unwrap_or(Value::Null);
    let number = |at: &str| usage.get(at).and_then(Value::as_u64).unwrap_or(0);
    super::usage(
        body,
        &usage,
        number("prompt_tokens"),
        cached(&usage),
        number("completion_tokens"),
        "completion_tokens_details",
    )
}

/// The input tokens a host read from its own cache. Each host names them its
/// own way, and a host that names none read none.
fn cached(usage: &Value) -> u64 {
    let at = |path: &[&str]| {
        path.iter()
            .try_fold(usage, |value, key| value.get(*key))
            .and_then(Value::as_u64)
    };
    at(&["prompt_tokens_details", "cached_tokens"])
        .or_else(|| at(&["prompt_cache_hit_tokens"]))
        .or_else(|| at(&["cache_read_input_tokens"]))
        .unwrap_or(0)
}

/// Why a host refused, by its status and its words.
/// The words say what a caller waits, when the host said.
pub(crate) fn failure(reply: &Reply) -> Failed {
    let status = reply.status;
    let body = reply.body.as_str();
    let lower = body.to_lowercase();
    let after = reply
        .header("retry-after")
        .and_then(|after| after.trim().parse::<u64>().ok());
    let wait = after
        .map(|after| format!(", and asks for {after} seconds first"))
        .unwrap_or_default();
    let words = format!("the host answered {status}{wait}: {}", squeak(body));
    match status {
        402 => Failed::Quota(words),
        429 if lower.contains("quota") || lower.contains("insufficient") => Failed::Quota(words),
        429 | 408 | 409 | 500..=599 => Failed::Retryable {
            why: words,
            after: after.map(Duration::from_secs),
        },
        401 => Failed::Fatal(words),
        413 => Failed::ContextTooLarge(words),
        400 | 422 | 404 if names_the_context(&lower) => Failed::ContextTooLarge(words),
        _ => Failed::Refused(words),
    }
}

/// Whether a host's words name the context as the fault.
fn names_the_context(lower: &str) -> bool {
    [
        "context",
        "too many tokens",
        "maximum context",
        "prompt is too long",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// The first part of a body, so one host's page does not fill a log.
fn squeak(body: &str) -> String {
    body.chars().take(300).collect()
}
