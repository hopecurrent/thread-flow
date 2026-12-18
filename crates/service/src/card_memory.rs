// SPDX-License-Identifier: LicenseRef-Proprietary
//! A card's memory: one entry in the card's session for each passage the
//! card's runs found, and the entry by which a person forgets them
//! (`specs/03-service.md`, `RUN-memory-card`; `design/data.md`).
//!
//! An entry holds where the passage is, never its text: the core reads it
//! again at the pointer's revision (`KB-authority`). It holds no denied path
//! (`KB-deny`) and no path on the device (`C-ai-unlinkable`); the writer
//! refuses one, and the reader leaves out one written by hand. Writer and
//! reader: the core. Nothing calls them yet beyond their tests.

use crate::resources::DEFAULT_DENY;
use crate::search::glob;
use crate::sessions::custom;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;
use thread_flow_ports::knowledge::Lines;

/// The `customType` of a memory entry in a card's session.
pub const MEMORY: &str = "thread-flow-memory";

/// The `customType` of the entry a person writes by forgetting the card's
/// memory: it hides every earlier memory entry and summary from every later
/// request.
pub const FORGOTTEN: &str = "thread-flow-forgotten";

/// The most memory entries a card holds; past that, the oldest are out.
pub const MEMORY_MOST: usize = 50;

/// Which layer of memory an entry belongs to. Only the card's exists today.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layer {
    /// The card's own memory.
    Card,
}

/// What found a passage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FoundBy {
    /// The character called the `look-up` tool.
    LookUp,
    /// The program searched with the person's words, with no model call.
    Push,
    /// The background job's queries.
    Search,
}

/// Where a passage is: its knowledge base, the folder, the path relative to
/// that folder, the revision, and the lines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pointer {
    /// The knowledge base the passage was found in.
    pub base: String,
    /// The folder resource the passage is in.
    pub folder: String,
    /// The path relative to the folder's root.
    pub path: String,
    /// The revision the index was built from.
    pub rev: String,
    /// The lines of the passage.
    pub lines: Lines,
}

/// One passage a card's run found, as its memory entry holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    /// The layer, `card`.
    pub layer: Layer,
    /// Where the passage is.
    pub pointer: Pointer,
    /// What found it.
    pub by: FoundBy,
    /// The query that found it.
    pub query: String,
    /// The turn that found it: the id of the session entry that opened it.
    pub turn: String,
}

/// Why a passage cannot go into a card's memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The path is on the denial list, the base's or the default one.
    Denied(String),
    /// The path is not relative to its folder: it names a place on the
    /// device.
    DevicePath(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Denied(path) => write!(f, "the path {path} is denied"),
            Refused::DevicePath(path) => {
                write!(f, "the path {path} is not relative to its folder")
            }
        }
    }
}

impl std::error::Error for Refused {}

fn on_device(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with('\\')
        || path.starts_with('~')
        || path.contains(':')
        || path.split(['/', '\\']).any(|part| part == "..")
}

fn denied(path: &str, deny: &[String]) -> bool {
    let matches = |pattern: &str| glob(pattern).is_ok_and(|glob| glob.is_match(path));
    deny.iter().any(|pattern| matches(pattern)) || DEFAULT_DENY.iter().any(|p| matches(p))
}

fn check(found: &Found, deny: &[String]) -> Result<(), Refused> {
    let path = &found.pointer.path;
    if on_device(path) {
        return Err(Refused::DevicePath(path.clone()));
    }
    if denied(path, deny) {
        return Err(Refused::Denied(path.clone()));
    }
    Ok(())
}

/// A found passage as one entry for the end of a card's session, in pi's
/// custom form, which pi keeps in the file and leaves out of the model's
/// context. `deny` is the base's denial list; the default one always holds.
///
/// # Errors
///
/// When the path is denied or names a place on the device.
pub fn memory_entry(
    entries: &[Value],
    found: &Found,
    deny: &[String],
    at: &str,
) -> Result<Value, Refused> {
    check(found, deny)?;
    let data = serde_json::to_value(found).unwrap_or(Value::Null);
    Ok(custom(entries, MEMORY, "m", data, at))
}

/// The entry that forgets the card's memory: every earlier memory entry and
/// summary is hidden from every later request.
#[must_use]
pub fn forgotten_entry(entries: &[Value], at: &str) -> Value {
    custom(entries, FORGOTTEN, "g", json!({}), at)
}

/// The entries after the session's last forgetting, or all of them when the
/// person never forgot. What is before is hidden from every later request.
#[must_use]
pub fn since_forgotten(entries: &[Value]) -> &[Value] {
    let start = entries
        .iter()
        .rposition(|entry| entry.get("customType") == Some(&Value::from(FORGOTTEN)))
        .map_or(0, |at| at.saturating_add(1));
    entries.get(start..).unwrap_or_default()
}

/// The card's memory as a request may use it, oldest first: the memory
/// entries no forgetting hides, the newest [`MEMORY_MOST`] of them. An entry
/// that does not read as one, or that holds a path the writer would refuse,
/// is left out. A session written before memory existed has none.
#[must_use]
pub fn memory(entries: &[Value]) -> Vec<Found> {
    let mut found: Vec<Found> = since_forgotten(entries)
        .iter()
        .filter(|entry| entry.get("customType") == Some(&Value::from(MEMORY)))
        .filter_map(|entry| entry.get("data"))
        .filter_map(|data| serde_json::from_value::<Found>(data.clone()).ok())
        .filter(|one| check(one, &[]).is_ok())
        .collect();
    let out = found.len().saturating_sub(MEMORY_MOST);
    found.drain(..out);
    found
}
