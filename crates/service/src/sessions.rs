// SPDX-License-Identifier: LicenseRef-Proprietary
//! A card's session, kept as pi keeps one: a file of JSON entries, one on
//! each line. The model host builds the entries; the core alone writes the
//! file, through the files port. Beside the sessions, the core keeps one audit
//! file of every check it made.
//!
//! Writer and reader of both files: the core. Shape of a session file: pi's
//! session format, version 3. Shape of the audit file: one [`Audit`] on each
//! line.

use serde::Serialize;
use serde_json::{Value, json};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use thread_flow_ports::Files;
use thread_flow_ports::host::LINE_BYTES;
use thread_flow_protocol::{
    ActionKind, Fault, FaultKind, LIMITS, LineWriter, LogLine, Part, Permission, cut,
};

/// The folder under the data folder that holds the sessions.
pub const FOLDER: &str = "sessions";

/// The audit file's name, in the data folder.
pub const AUDIT: &str = "audit.jsonl";

/// The file of a card's session.
#[must_use]
pub fn file(data: &Path, card: u64) -> PathBuf {
    data.join(FOLDER).join(format!("card-{card}.jsonl"))
}

/// The file of a character's session: the character's memory across cards
#[must_use]
pub fn character_file(data: &Path, name: &str) -> PathBuf {
    data.join(FOLDER).join(format!("character-{name}.jsonl"))
}

fn line(value: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(value).map_err(io::Error::other)?;
    line.push(b'\n');
    if line.len() > LINE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the entry is too large",
        ));
    }
    Ok(line)
}

/// Adds one entry to the end of a card's session.
///
/// # Errors
///
/// When the entry is larger than a line carries, or the device refuses. The
/// file is then as it was.
pub fn append(files: &mut dyn Files, data: &Path, card: u64, entry: &Value) -> io::Result<()> {
    files.append(&file(data, card), &line(entry)?)
}

/// A card's session, oldest entry first. A card with no session has no entry.
///
/// # Errors
///
/// When the device refuses, or a line is not JSON: the session is then
/// broken, and the core starts no run on it.
pub fn entries(files: &dyn Files, data: &Path, card: u64) -> io::Result<Vec<Value>> {
    let bytes = match files.read(&file(data, card)) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    bytes
        .split(|&b| b == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::from_slice(line)
                .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
        })
        .collect()
}

/// The custom type of the entry the core writes for a fault on a card.
pub const FAULT_TYPE: &str = "thread-flow-fault";

/// The id of the entry a new entry hangs on: the last entry of the session's
/// tree. The header names the session, not an entry of that tree.
fn parent_of(entries: &[Value]) -> Value {
    entries
        .iter()
        .rev()
        .filter(|entry| entry.get("type") != Some(&Value::from("session")))
        .find_map(|entry| entry.get("id").cloned())
        .unwrap_or(Value::Null)
}

/// One entry the core adds to a card's session, in pi's custom form, which pi
/// keeps in the file and leaves out of the model's context: its type, its
/// prefix in the id, its data, and its time. It hangs on [`parent_of`], and
/// its id is the session's length after `prefix`, so no two of a session's
/// entries share one.
fn custom(entries: &[Value], kind: &str, prefix: &str, data: Value, at: &str) -> Value {
    json!({
        "type": "custom",
        "customType": kind,
        "data": data,
        "id": format!("{prefix}{:07x}", entries.len()),
        "parentId": parent_of(entries),
        "timestamp": at,
    })
}

/// A fault as one entry for the end of a card's session, in pi's shape for
/// an entry an application adds: pi keeps it in the file and leaves it out
/// of the model's context. It hangs on the session's last entry, and its id
/// is the session's length, so no two faults of a session share one.
#[must_use]
pub fn fault_entry(entries: &[Value], fault: &Fault) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("part".to_owned(), json!(fault.part));
    map.insert("kind".to_owned(), json!(fault.kind));
    if let Some(ref text) = fault.text {
        map.insert("text".to_owned(), Value::from(text.as_str()));
    }
    custom(entries, FAULT_TYPE, "f", Value::Object(map), &fault.at)
}

/// What a fault entry carries, read back out of its data: the kind it was
/// written with, the part it names, and its words when it has any
/// (`NOTIFY-content` in `specs/03-service.md`). None when the entry is not a
/// fault, or when its kind is not one a fault is written with.
#[must_use]
pub fn fault_kind_type_read_back(entry: &Value) -> Option<(FaultKind, Part, Option<&str>)> {
    let is_fault = entry.get("type") == Some(&Value::from("custom"))
        && entry.get("customType") == Some(&Value::from(FAULT_TYPE));
    if !is_fault {
        return None;
    }
    let kind = serde_json::from_value(entry.pointer("/data/kind")?.clone()).ok()?;
    let part = serde_json::from_value(entry.pointer("/data/part")?.clone()).ok()?;
    Some((kind, part, fault_text(entry)))
}

/// The words of a fault entry; none when the entry is not one, or when
/// the fault entry has no words.
fn fault_text(entry: &Value) -> Option<&str> {
    let is_fault = entry.get("type") == Some(&Value::from("custom"))
        && entry.get("customType") == Some(&Value::from(FAULT_TYPE));
    is_fault
        .then(|| entry.pointer("/data/text").and_then(Value::as_str))
        .flatten()
}

/// The words of a model request that failed; none when the entry is not an
/// assistant's message that ended in an error, or when the error has no
/// message.
fn request_error(entry: &Value) -> Option<&str> {
    let message = entry.get("message")?;
    let failed = message.get("role").and_then(Value::as_str) == Some("assistant")
        && message.get("stopReason").and_then(Value::as_str) == Some("error");
    failed
        .then(|| message.get("errorMessage").and_then(Value::as_str))
        .flatten()
}

/// Why the session's last run failed: the words of a fault at its end, or
/// of its last model request when that failed. A fault entry is the
/// authority; when no fault entry exists, the last model request's
/// `errorMessage` is the text. None when the last thing the character did
/// went well, or the session is empty.
#[must_use]
pub fn last_failure(entries: &[Value]) -> Option<&str> {
    entries.iter().rev().find_map(|entry| {
        if let Some(text) = fault_text(entry) {
            return Some(Some(text));
        }
        let message = entry.get("message")?;
        (message.get("role").and_then(Value::as_str) == Some("assistant"))
            .then(|| request_error(entry))
    })?
}

fn texts(content: &Value) -> Vec<String> {
    match content {
        Value::String(text) => vec![text.clone()],
        Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str).map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// The field the core adds to a session entry that holds the person's own
/// words to the card maker.
pub const WRITTEN_BY: &str = "writtenBy";

/// The value of [`WRITTEN_BY`] for the person.
pub const THE_PERSON: &str = "person";

/// The entry marked as the person's words, when it is a user message whose
/// text is exactly `said`. The host that hands the entry over is not
/// trusted to speak for the person, so the core marks only what it sent as
/// the person's words itself.
#[must_use]
pub fn marked_as_said(entry: &Value, said: &str) -> Option<Value> {
    let message = entry
        .get("message")
        .filter(|_| entry.get("type") == Some(&Value::from("message")))?;
    if message.get("role").and_then(Value::as_str) != Some("user") {
        return None;
    }
    let text: String = texts(message.get("content").unwrap_or(&Value::Null)).concat();
    if text != said {
        return None;
    }
    let mut marked = entry.clone();
    let object = marked.as_object_mut()?;
    object.insert(WRITTEN_BY.to_owned(), Value::from(THE_PERSON));
    Some(marked)
}

/// The `customType` of the entry the core writes when a doer asks the
/// person a question.
pub const QUESTION: &str = "thread-flow-question";

/// A doer's question as one entry for its card's session, in pi's custom
/// form, which pi keeps in the file and leaves out of the model's context.
/// The question belongs to the session, so a restart still says what the
/// card waits on, and a later run reads it.
#[must_use]
pub fn question_entry(entries: &[Value], question: &str, at: &str) -> Value {
    custom(entries, QUESTION, "q", json!({ "question": question }), at)
}

/// What a doer asked the person and what the person said, from a session's
/// own entries: the pairs the person answered, oldest first, and the last
/// question no answer follows. None for the question when the session holds
/// none, or ends with the ask answered, since the answer is there and the run
/// went on.
#[must_use]
pub fn exchanges(entries: &[Value]) -> (Vec<(&str, &str)>, Option<&str>) {
    let mut closed = Vec::new();
    let mut asked: Option<&str> = None;
    for entry in entries {
        match entry.get("customType").and_then(Value::as_str) {
            Some(QUESTION) => {
                asked = entry.pointer("/data/question").and_then(Value::as_str);
            }
            Some(ANSWERED) => {
                let Some(answer) = entry.pointer("/data/answer").and_then(Value::as_str) else {
                    continue;
                };
                if let Some(question) = asked.take() {
                    closed.push((question, answer));
                }
            }
            _ => {}
        }
    }
    (closed, asked)
}

/// The question a card waits on: the last question of its session that no
/// answer follows. None when the session holds none, or answered them all.
#[must_use]
pub fn open_question(entries: &[Value]) -> Option<&str> {
    exchanges(entries).1
}

/// The `customType` of the entry the core writes when the person answers a
/// doer's question: the line that closes the ask in the session.
pub const ANSWERED: &str = "thread-flow-answer";

/// The person's answer as one entry for the card's session, after the
/// question it answers.
#[must_use]
pub fn answer_entry(entries: &[Value], answer: &str, at: &str) -> Value {
    custom(entries, ANSWERED, "a", json!({ "answer": answer }), at)
}

/// The `customType` of the entry the core writes for a draft's notes: the card
/// maker's side of the conversation, as it stands after each turn.
pub const NOTES: &str = "thread-flow-notes";

/// A draft's notes as one entry for its card's session, so a restart brings
/// back the question the card maker asked, whether it had enough, the doer the
/// person picked, and the fan-out it suggested. Each entry holds the whole
/// state, so the last one in the session is the one that counts.
#[must_use]
pub fn notes_entry(entries: &[Value], notes: &Value, at: &str) -> Value {
    custom(entries, NOTES, "n", notes.clone(), at)
}

/// The last notes entry of a card's session, when it holds one.
#[must_use]
pub fn last_notes(entries: &[Value]) -> Option<&Value> {
    entries
        .iter()
        .rev()
        .find(|entry| entry.get("customType") == Some(&Value::from(NOTES)))
        .and_then(|entry| entry.get("data"))
}

/// The `customType` of an explanation's entry in a session.
pub const EXPLANATION: &str = "thread-flow-explanation";

/// Adds a model's explanation to the end of a card's session, as an entry of
/// its own in pi's custom form, which pi never sends to a model, carrying its
/// time. A session with no entry gets pi's header first, so pi reads it as
/// its own. `cwd` is the working folder, for the header.
///
/// # Errors
///
/// When the session cannot be read, the entry is larger than a line carries,
/// or the device refuses.
pub fn explanation(
    files: &mut dyn Files,
    data: &Path,
    card: u64,
    cwd: &str,
    text: &str,
    now: SystemTime,
) -> io::Result<()> {
    let existing = entries(files, data, card)?;
    let at = rfc3339(now);
    if existing.is_empty() {
        let header = serde_json::json!({
            "type": "session",
            "version": 3,
            "id": format!("card-{card}"),
            "timestamp": at,
            "cwd": cwd,
        });
        append(files, data, card, &header)?;
    }
    // The header's id names the session, not an entry of its tree.
    let tree: Vec<&Value> = existing
        .iter()
        .filter(|entry| entry.get("type") != Some(&Value::from("session")))
        .collect();
    let ids: Vec<&str> = tree
        .iter()
        .filter_map(|entry| entry.get("id").and_then(Value::as_str))
        .collect();
    let id = (existing.len()..)
        .map(|n| format!("x{n:07x}"))
        .find(|id| !ids.contains(&id.as_str()))
        .unwrap_or_default();
    let parent = tree
        .iter()
        .rev()
        .find_map(|entry| entry.get("id").and_then(Value::as_str));
    let entry = serde_json::json!({
        "type": "custom",
        "customType": EXPLANATION,
        "id": id,
        "parentId": parent,
        "timestamp": at,
        "data": { "text": text },
    });
    append(files, data, card, &entry)
}

fn lines_of(entry: &Value) -> Vec<LogLine> {
    let is_fault = entry.get("type") == Some(&Value::from("custom"))
        && entry.get("customType") == Some(&Value::from(FAULT_TYPE));
    if is_fault {
        let text = cut(fault_text(entry).unwrap_or(""), LIMITS.text_bytes);
        return if text.trim().is_empty() {
            Vec::new()
        } else {
            vec![LogLine {
                writer: LineWriter::Fault,
                text,
            }]
        };
    }
    if entry.get("type") == Some(&Value::from("custom"))
        && entry.get("customType") == Some(&Value::from(EXPLANATION))
    {
        let text = entry
            .pointer("/data/text")
            .and_then(Value::as_str)
            .unwrap_or("");
        return if text.trim().is_empty() {
            Vec::new()
        } else {
            vec![LogLine {
                writer: LineWriter::Explanation,
                text: cut(text, LIMITS.text_bytes),
            }]
        };
    }
    let Some(message) = entry
        .get("message")
        .filter(|_| entry.get("type") == Some(&Value::from("message")))
    else {
        return Vec::new();
    };
    let content = message.get("content").unwrap_or(&Value::Null);
    let said = |writer: LineWriter| {
        texts(content)
            .into_iter()
            .filter(|text| !text.trim().is_empty())
            .map(move |text| LogLine {
                writer,
                text: cut(&text, LIMITS.text_bytes),
            })
            .collect::<Vec<_>>()
    };
    match message.get("role").and_then(Value::as_str) {
        // A user message is the core's own words to the character, unless the
        // core marked it as the person's own words to the card maker when it
        // wrote it: the host that hands the entry over is not trusted to
        // speak for the person.
        Some("user") if entry.get(WRITTEN_BY).and_then(Value::as_str) == Some(THE_PERSON) => {
            said(LineWriter::Person)
        }
        Some("user") => said(LineWriter::Check),
        Some("toolResult") => said(LineWriter::Tool),
        Some("assistant") => {
            let mut lines = said(LineWriter::Character);
            for block in content.as_array().into_iter().flatten() {
                if block.get("type").and_then(Value::as_str) == Some("toolCall") {
                    let name = block.get("name").and_then(Value::as_str).unwrap_or("");
                    let args = block
                        .get("arguments")
                        .map(Value::to_string)
                        .unwrap_or_default();
                    let text = cut(&format!("{name} {args}"), LIMITS.text_bytes);
                    lines.push(LogLine {
                        writer: LineWriter::Character,
                        text,
                    });
                }
            }
            // A request that failed carries no text, only its error; the
            // person sees why the run ended.
            if let Some(why) = request_error(entry) {
                lines.push(LogLine {
                    writer: LineWriter::Fault,
                    text: cut(
                        &format!("the model request failed: {why}"),
                        LIMITS.text_bytes,
                    ),
                });
            }
            lines
        }
        _ => Vec::new(),
    }
}

/// The end of a session as lines a person reads, `most` at most, with the
/// count of earlier lines left out.
#[must_use]
pub fn log(entries: &[Value], most: usize) -> (Vec<LogLine>, u64) {
    let mut lines: Vec<LogLine> = entries.iter().flat_map(lines_of).collect();
    let more = lines.len().saturating_sub(most);
    lines.drain(..more);
    (lines, more as u64)
}

/// How one check ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decided {
    /// The permissions let it happen with no question.
    Alone,
    /// The permissions never allow it.
    Never,
    /// The character proposed it, and the person allowed it.
    Allowed,
    /// The character proposed it, and the person refused it.
    Refused,
}

/// One line of the audit file: a check the core made on an action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Audit {
    /// When, RFC 3339, UTC, to the second.
    pub at: String,
    /// The card whose character asked.
    pub card: u64,
    /// The tool.
    pub tool: String,
    /// The kind of action, when the check knew the tool.
    pub action: Option<ActionKind>,
    /// What the permissions said.
    pub permission: Permission,
    /// How it ended.
    pub decided: Decided,
    /// What the call would do.
    pub summary: String,
}

/// A time as RFC 3339, UTC, to the second (the spec's
/// `decided-rfc3339-utc-time`).
#[must_use]
pub fn rfc3339(time: SystemTime) -> String {
    humantime::format_rfc3339_seconds(time).to_string()
}

/// Adds one check to the audit file.
///
/// # Errors
///
/// When the device refuses.
pub fn audit(files: &mut dyn Files, data: &Path, record: &Audit) -> io::Result<()> {
    files.append(&data.join(AUDIT), &line(record)?)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::panic,
        reason = "a test fails loudly with expect and panic; this is test code, not shipped source (ADR 0016)"
    )]

    use super::{fault_entry, fault_kind_type_read_back};
    use serde_json::json;
    use thread_flow_protocol::{Fault, FaultKind, Part};

    /// `NOTIFY-content`: a fault's kind and the part it names are kept through
    /// the entry and read back as the fault was built.
    #[test]
    fn fault_kind_type_a_fault_survives_fault_entry_and_reads_back() {
        let fault = Fault {
            at: String::from("2026-12-05T10:00:00Z"),
            part: Part::Host,
            kind: FaultKind::Overran,
            card: Some(3),
            text: Some(String::from("it kept going")),
        };
        let entry = fault_entry(&[], &fault);
        assert_eq!(entry.pointer("/data/kind"), Some(&json!("overran")));
        assert_eq!(
            fault_kind_type_read_back(&entry),
            Some((FaultKind::Overran, Part::Host, Some("it kept going")))
        );
        let bare = fault_entry(
            &[],
            &Fault {
                card: None,
                text: None,
                ..fault
            },
        );
        assert_eq!(
            fault_kind_type_read_back(&bare),
            Some((FaultKind::Overran, Part::Host, None))
        );
    }

    /// An entry that is not a fault, or whose kind is not one a fault is
    /// written with, reads back as no fault rather than a guessed kind.
    #[test]
    fn fault_kind_type_an_entry_that_is_no_fault_reads_back_as_none() {
        let message = json!({ "type": "message", "message": { "role": "user" } });
        assert_eq!(fault_kind_type_read_back(&message), None);
        let unknown = json!({ "type": "custom", "customType": "thread-flow-fault",
                              "data": { "part": "host", "kind": "melted" } });
        assert_eq!(fault_kind_type_read_back(&unknown), None);
        let unplaced = json!({ "type": "custom", "customType": "thread-flow-fault",
                               "data": { "kind": "other" } });
        assert_eq!(fault_kind_type_read_back(&unplaced), None);
    }
}
