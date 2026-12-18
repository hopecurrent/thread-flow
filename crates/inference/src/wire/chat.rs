// SPDX-License-Identifier: LicenseRef-Proprietary
//! OpenAI's chat completions, the wire most hosts speak.
//! The adapter reads a host's profile and states only what that profile
//! allows.

use crate::call::{Call, Ending, Message, Part, Role, Shape, ToolCall, Turn, Usage};
use crate::failed::Failed;
use crate::profile::{EffortField, Profile};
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
    // The call's own effort, else the profile's, in the field the profile
    // names (`INF-effort`).
    if let Some(effort) = call.sampling.reasoning.or(profile.quirks.effort) {
        match profile.quirks.effort_field {
            EffortField::Reasoning => {
                object.insert(String::from("reasoning"), json!({"effort": effort}));
            }
            EffortField::ReasoningEffort => {
                object.insert(String::from("reasoning_effort"), json!(effort));
            }
        }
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

/// The request of [`request`], asking the host to stream its answer and to
/// state its usage in the last piece.
///
/// # Errors
///
/// As [`request`].
pub(crate) fn request_streamed(
    profile: &Profile,
    call: &Call,
    key: Option<&str>,
) -> Result<Request, Failed> {
    let mut request = request(profile, call, key)?;
    let mut body: Value = serde_json::from_str(&request.body)
        .map_err(|err| Failed::Fatal(format!("a request is JSON: {err}")))?;
    body["stream"] = json!(true);
    body["stream_options"] = json!({"include_usage": true});
    request.body = body.to_string();
    Ok(request)
}

/// The JSON of each piece a streamed body holds, in order: every `data:`
/// line but the one that says the stream is done.
fn pieces(body: &str) -> impl Iterator<Item = Value> + '_ {
    body.lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(str::trim)
        .filter(|data| *data != "[DONE]")
        .filter_map(|data| serde_json::from_str(data).ok())
}

/// The words one line of a streamed body adds to the answer, when it adds
/// any. Reasoning is not the answer's words.
#[must_use]
pub fn piece(line: &str) -> Option<String> {
    let data = line.strip_prefix("data:")?.trim();
    let chunk: Value = serde_json::from_str(data).ok()?;
    chunk
        .get("choices")?
        .get(0)?
        .get("delta")?
        .get("content")?
        .as_str()
        .filter(|words| !words.is_empty())
        .map(str::to_owned)
}

/// One tool call put together from its pieces: the id, the name, and the
/// arguments as text, each piece adding to them.
#[derive(Default)]
struct Gathered {
    id: String,
    name: String,
    arguments: String,
}

/// The turn a streamed chat reply holds: its pieces of words joined, each
/// tool call put together from its pieces, how it ended, and the usage its
/// last piece states (`INF-stream`).
pub(crate) fn read_streamed(reply: Reply, shape: &Shape) -> Result<Turn, Failed> {
    if !(200..300).contains(&reply.status) {
        return Err(failure(&reply));
    }
    let mut words = String::new();
    let mut thought = String::new();
    let mut refusal = String::new();
    let mut calls: std::collections::BTreeMap<u64, Gathered> = std::collections::BTreeMap::new();
    let mut finish: Option<String> = None;
    let mut stated = Value::Null;
    let mut any = false;
    for chunk in pieces(&reply.body) {
        any = true;
        let choice = chunk.get("choices").and_then(|choices| choices.get(0));
        if let Some(status) = named_fault(&chunk, choice) {
            return Err(failure(&Reply {
                status,
                headers: reply.headers.clone(),
                body: chunk.to_string(),
            }));
        }
        if chunk.get("usage").is_some_and(|usage| !usage.is_null()) {
            stated = chunk.clone();
        }
        let Some(choice) = choice else {
            continue;
        };
        let delta = choice.get("delta").cloned().unwrap_or(Value::Null);
        if let Some(said) = delta.get("content").and_then(Value::as_str) {
            words.push_str(said);
        }
        if let Some(thought_piece) = reasoning(&delta) {
            thought.push_str(thought_piece);
        }
        if let Some(refused) = delta.get("refusal").and_then(Value::as_str) {
            refusal.push_str(refused);
        }
        for part in delta
            .get("tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let at = part.get("index").and_then(Value::as_u64).unwrap_or(0);
            let call = calls.entry(at).or_default();
            if let Some(id) = part.get("id").and_then(Value::as_str) {
                call.id = id.to_owned();
            }
            let function = part.get("function");
            if let Some(name) = function.and_then(|f| f.get("name")).and_then(Value::as_str) {
                call.name.push_str(name);
            }
            if let Some(arguments) = function
                .and_then(|f| f.get("arguments"))
                .and_then(Value::as_str)
            {
                call.arguments.push_str(arguments);
            }
        }
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            finish = Some(reason.to_owned());
        }
    }
    if !any {
        return Err(Failed::Refused(String::from("the reply holds no answer")));
    }
    let tool_calls = calls
        .into_values()
        .filter_map(|call| {
            tool_call(&json!({
                "id": call.id,
                "function": {"name": call.name, "arguments": call.arguments},
            }))
        })
        .collect();
    turn_of(
        Some(words),
        Some(thought),
        Some(refusal),
        tool_calls,
        finish.as_deref(),
        usage(&stated),
        shape,
    )
}

/// The status a reply of 200 should have had, when the host met a fault and
/// names it in the body or in its first choice.
fn named_fault(body: &Value, choice: Option<&Value>) -> Option<u16> {
    body.get("error")
        .or_else(|| choice.and_then(|choice| choice.get("error")))
        .and_then(|fault| fault.get("code"))
        .and_then(Value::as_u64)
        .and_then(|code| u16::try_from(code).ok())
}

/// The reasoning a message or a streamed piece carries, apart from its
/// answer: `reasoning_content` (llama.cpp's server), else `reasoning`
/// (Ollama's `openai/openai.go`, OpenRouter), read in that order as the
/// Vercel AI SDK's `openai-compatible` chat model reads them
/// (`INF-thought`). The OpenAI OpenAPI document's
/// `ChatCompletionResponseMessage` has neither field.
fn reasoning(said: &Value) -> Option<&str> {
    said.get("reasoning_content")
        .and_then(Value::as_str)
        .or_else(|| said.get("reasoning").and_then(Value::as_str))
}

/// The failure a reply's `finish_reason` or its `refusal` names, when it
/// names one (`INF-finish`).
fn finished_without_a_turn(finish: Option<&str>, refusal: Option<&str>) -> Option<Failed> {
    // The OpenAI OpenAPI document's `ChatCompletionResponseMessage.refusal`
    // holds the model's refusal; the Vercel AI SDK's
    // `mapOpenAICompatibleFinishReason` reads a reply that has one as
    // `content-filter` even when it ended `stop`.
    if let Some(refused) = refusal.filter(|refused| !refused.is_empty()) {
        return Some(Failed::Refused(format!(
            "the model refused: {}",
            squeak(refused)
        )));
    }
    match finish {
        // The OpenAPI document's `finish_reason`: "`content_filter` if
        // content was omitted due to a flag from our content filters".
        Some("content_filter") => Some(Failed::Refused(String::from(
            "the host's content filter withheld the answer",
        ))),
        // OpenRouter's errors page, "Mid-stream errors": a fault met after
        // the reply began ends it with `finish_reason: "error"`.
        Some("error") => Some(Failed::passing(
            "the host met a fault while the model answered",
        )),
        _ => None,
    }
}

/// The turn of `text`, the model's `thought`, `tool_calls`, the reason it
/// finished, and `usage`, its JSON read when the shape asks for JSON.
///
/// # Errors
///
/// The failure [`finished_without_a_turn`] names, and [`Failed::Empty`] for a
/// reply with no text and no tool call (`INF-empty`).
fn turn_of(
    text: Option<String>,
    thought: Option<String>,
    refusal: Option<String>,
    tool_calls: Vec<ToolCall>,
    finish: Option<&str>,
    usage: Usage,
    shape: &Shape,
) -> Result<Turn, Failed> {
    if let Some(failed) = finished_without_a_turn(finish, refusal.as_deref()) {
        return Err(failed);
    }
    let text = text.filter(|text| !text.is_empty());
    let thought = thought.filter(|thought| !thought.is_empty());
    // OpenRouter's errors page, "When no content is generated": a 200 with
    // empty `content` and `finish_reason: "length"` is a reasoning model
    // that spent its whole `max_tokens` on reasoning, and asking again does
    // not help.
    if text.is_none() && tool_calls.is_empty() {
        return Err(Failed::Empty(match finish {
            Some("length") => String::from(
                "the model gave no answer text: it reached its token limit first, \
                 so a larger limit or less reasoning may answer",
            ),
            _ => String::from("the model gave no answer text"),
        }));
    }
    // The OpenAPI document's `finish_reason` names `stop`, `length`,
    // `tool_calls`, and the deprecated `function_call`; any other value ends
    // as the Vercel AI SDK's `other` does, and no value as `stop`.
    let ended = match finish {
        Some("stop") | None => Ending::Stop,
        Some("length") => Ending::Length,
        Some("tool_calls" | "function_call") => Ending::Tool,
        Some(_) => Ending::Other,
    };
    let json = match shape {
        Shape::Text | Shape::Object | Shape::Typed { .. } => None,
        Shape::Json { .. } => text
            .as_deref()
            .and_then(|said| serde_json::from_str(said).ok()),
    };
    Ok(Turn {
        text,
        thought,
        tool_calls,
        json,
        typed: None,
        usage,
        ended,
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
    if let Some(status) = named_fault(&body, choice) {
        return Err(failure(&Reply { status, ..reply }));
    }
    let choice =
        choice.ok_or_else(|| Failed::Refused(String::from("the reply holds no answer")))?;
    let message = choice.get("message").cloned().unwrap_or(Value::Null);
    let text = message
        .get("content")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let thought = reasoning(&message).map(str::to_owned);
    let refusal = message
        .get("refusal")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let tool_calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .map(|calls| calls.iter().filter_map(tool_call).collect())
        .unwrap_or_default();
    turn_of(
        text,
        thought,
        refusal,
        tool_calls,
        choice.get("finish_reason").and_then(Value::as_str),
        usage(&body),
        shape,
    )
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
