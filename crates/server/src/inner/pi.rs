// SPDX-License-Identifier: LicenseRef-Proprietary
//! The session's format, which is pi's, version 3, and the messages the port
//! takes. A run keeps every message as
//! one entry; this turns entries into the messages a call carries, and a
//! message back into the entries the core keeps.
//!
//! What is kept of a message: its role, its text, its tool calls with their
//! arguments, and a tool result's text with whether it failed. A model's
//! reasoning, an image, and what a provider adds of its own stay out, so a
//! session started again sends the model only what is kept.

use thread_flow_inference::{Message, Part, Role, ToolCall};

/// The session format's version, which is pi's, version 3.
pub const VERSION: u64 = 3;
use serde_json::{Value, json};

/// The entries a session keeps for one message: one for a message, and one
/// for each tool result a message carries.
#[must_use]
pub fn entries(message: &Message, at_ms: u64, id: &str) -> Vec<Value> {
    match message.role {
        Role::System => vec![wrapped("system", message, at_ms, id)],
        Role::Person => vec![wrapped("user", message, at_ms, id)],
        Role::Model => vec![wrapped("assistant", message, at_ms, id)],
        Role::Tool => message
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::Result {
                    call,
                    content,
                    error,
                } => Some(json!({
                    "type": "message",
                    "id": id,
                    "message": {
                        "role": "toolResult",
                        "toolCallId": call,
                        "content": [json!({"type": "text", "text": content})],
                        "isError": error,
                    },
                    "timestamp": at_ms,
                })),
                _ => None,
            })
            .collect(),
    }
}

/// A message, as the session keeps it inside its entry.
fn wrapped(role: &str, message: &Message, at_ms: u64, id: &str) -> Value {
    let content = match message.role {
        Role::Model => parts(message),
        Role::Tool => Vec::new(),
        _ => parts(message),
    };
    let stop = if calls(message).is_empty() {
        "stop"
    } else {
        "toolUse"
    };
    json!({
        "type": "message",
        "id": id,
        "message": {
            "role": role,
            "content": content,
            "stopReason": stop,
        },
        "timestamp": at_ms,
    })
}

/// The messages a session's entries hold, oldest first.
#[must_use]
pub fn messages(entries: &[Value]) -> Vec<Message> {
    entries
        .iter()
        .filter_map(|entry| {
            let message = entry.get("message").unwrap_or(entry);
            one(message)
        })
        .collect()
}

/// One entry of the session, as a message.
fn one(message: &Value) -> Option<Message> {
    let role = message.get("role")?.as_str()?;
    let content = message.get("content").cloned().unwrap_or(Value::Null);
    match role {
        "system" => Some(Message {
            role: Role::System,
            parts: text_parts(&content),
        }),
        "user" => Some(Message {
            role: Role::Person,
            parts: text_parts(&content),
        }),
        "assistant" => {
            let mut parts = text_parts(&content);
            if let Some(blocks) = content.as_array() {
                for block in blocks {
                    parts.extend(call_part(block));
                }
            }
            Some(Message {
                role: Role::Model,
                parts,
            })
        }
        "toolResult" => Some(Message {
            role: Role::Tool,
            parts: vec![Part::Result {
                call: message
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                content: words(&content).join("\n"),
                error: message
                    .get("isError")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            }],
        }),
        _ => None,
    }
}

/// The text parts of a message's content, which a session keeps as blocks.
fn text_parts(content: &Value) -> Vec<Part> {
    words(content)
        .into_iter()
        .map(|text| Part::Text { text })
        .collect()
}

/// The words of a content, whether it holds one string or blocks of text.
fn words(content: &Value) -> Vec<String> {
    match content {
        Value::String(text) => vec![text.clone()],
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// A tool call the session kept, as a part.
fn call_part(block: &Value) -> Option<Part> {
    if block.get("type").and_then(Value::as_str) != Some("toolCall") {
        return None;
    }
    Some(Part::Call(ToolCall {
        id: block.get("id")?.as_str()?.to_owned(),
        name: block.get("name")?.as_str()?.to_owned(),
        arguments: block.get("arguments").cloned().unwrap_or(Value::Null),
    }))
}

/// A message's parts, as the session keeps them.
fn parts(message: &Message) -> Vec<Value> {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Text { text } => Some(json!({"type": "text", "text": text})),
            Part::Call(call) => Some(json!({
                "type": "toolCall",
                "id": call.id,
                "name": call.name,
                "arguments": call.arguments,
            })),
            Part::Other(other) => Some(other.clone()),
            Part::Result { .. } => None,
        })
        .collect()
}

/// The tool calls a message carries, in order.
#[must_use]
pub fn calls(message: &Message) -> Vec<ToolCall> {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Call(call) => Some(call.clone()),
            _ => None,
        })
        .collect()
}

/// The words a message says, its parts joined.
#[must_use]
pub fn said(message: &Message) -> String {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<&str>>()
        .join("")
}
