// SPDX-License-Identifier: LicenseRef-Proprietary
//! A card's running summary: an entry in the card's session that stands, in
//! a request, for the turns up to the message it names
//! (`specs/03-service.md`, `RUN-summary`; `design/data.md`).
//!
//! The summary is derived: it replaces its turns in a request, never in the
//! session, so the session's messages alone can make it again. Forgetting the
//! card's memory hides it with the memory entries ([`card_memory`]). Writer
//! and reader: the core. Nothing calls them yet beyond their tests.
//!
//! [`card_memory`]: crate::card_memory

use crate::card_memory::since_forgotten;
use crate::sessions::custom;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// The `customType` of a summary entry in a card's session.
pub const SUMMARY: &str = "thread-flow-summary";

/// A card's running summary, one field for each thing it keeps, and the last
/// message it covers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// What the person wants on the card.
    pub wants: String,
    /// What the person has decided.
    pub decided: Vec<String>,
    /// What the character has done.
    pub done: Vec<String>,
    /// What stays open.
    pub open: Vec<String>,
    /// The facts the turns established, such as names, numbers, and files.
    pub facts: Vec<String>,
    /// The id of the last message the summary covers.
    pub covers: String,
}

impl Summary {
    /// Whether the summary holds no text: a job whose reply is this has
    /// failed, and the previous summary stands.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let blank = |text: &String| text.trim().is_empty();
        blank(&self.wants)
            && [&self.decided, &self.done, &self.open, &self.facts]
                .iter()
                .all(|list| list.iter().all(blank))
    }
}

/// Why a summary is not kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotKept {
    /// The summary holds no text.
    Empty,
    /// The message it says it covers is not in the session.
    Unknown(String),
}

impl fmt::Display for NotKept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotKept::Empty => write!(f, "the summary holds no text"),
            NotKept::Unknown(id) => write!(f, "the session holds no message {id}"),
        }
    }
}

impl std::error::Error for NotKept {}

/// Whether the entry is a message whose id is `id`.
fn is_message(entry: &Value, id: &str) -> bool {
    entry.get("type") == Some(&Value::from("message"))
        && entry.get("id").and_then(Value::as_str) == Some(id)
}

/// A summary as one entry for the end of a card's session, in pi's custom
/// form, which pi keeps in the file and leaves out of the model's context.
///
/// # Errors
///
/// When the summary holds no text, or the message it covers is not in the
/// session.
pub fn summary_entry(entries: &[Value], summary: &Summary, at: &str) -> Result<Value, NotKept> {
    if summary.is_empty() {
        return Err(NotKept::Empty);
    }
    if !entries
        .iter()
        .any(|entry| is_message(entry, &summary.covers))
    {
        return Err(NotKept::Unknown(summary.covers.clone()));
    }
    let data = serde_json::to_value(summary).unwrap_or(Value::Null);
    Ok(custom(entries, SUMMARY, "s", data, at))
}

/// The card's current summary: the newest summary entry no forgetting hides,
/// that holds text and names a message before it. None when the session has
/// none, as one written before summaries existed.
#[must_use]
pub fn summary(entries: &[Value]) -> Option<Summary> {
    let shown = since_forgotten(entries);
    shown.iter().enumerate().rev().find_map(|(at, entry)| {
        if entry.get("customType") != Some(&Value::from(SUMMARY)) {
            return None;
        }
        let one: Summary = serde_json::from_value(entry.get("data")?.clone()).ok()?;
        let before = shown.get(..at)?;
        let placed = before
            .iter()
            .any(|earlier| is_message(earlier, &one.covers));
        (placed && !one.is_empty()).then_some(one)
    })
}

/// The session without its summary entries: what a summary is made again
/// from, by summarizing its messages in order. Every message stays, since a
/// summary replaces its turns only in a request.
#[must_use]
pub fn without_summaries(entries: &[Value]) -> Vec<Value> {
    entries
        .iter()
        .filter(|entry| entry.get("customType") != Some(&Value::from(SUMMARY)))
        .cloned()
        .collect()
}
