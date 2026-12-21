// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card's running summary in its session (`src/summary.rs`;
//! `specs/03-service.md`, `RUN-summary`): the entry's fields and the message
//! it covers, writing one and reading the newest back, that it never
//! replaces a message in the session, forgetting, and a session written
//! before summaries existed.

use serde_json::{Value, json};
use std::path::Path;
use thread_flow_protocol::LIMITS;
use thread_flow_service::card_memory::forgotten_entry;
use thread_flow_service::fakes::MemoryFiles;
use thread_flow_service::sessions::{append, entries, log};
use thread_flow_service::summary::{
    NotKept, SUMMARY, Summary, summary, summary_entry, without_summaries,
};

const AT: &str = "2026-12-18T12:00:00Z";

fn message(id: &str, role: &str, text: &str) -> Value {
    json!({
        "type": "message",
        "id": id,
        "parentId": null,
        "timestamp": "2026-12-18T12:00:00.000Z",
        "message": { "role": role, "content": text },
    })
}

fn turns() -> Vec<Value> {
    vec![
        message("u1", "user", "rename the report to q3.md"),
        message("a1", "assistant", "renamed it"),
        message("u2", "user", "now add a title"),
        message("a2", "assistant", "added one"),
    ]
}

fn a_summary(covers: &str, wants: &str) -> Summary {
    Summary {
        wants: wants.to_owned(),
        decided: vec![String::from("the report is q3.md")],
        done: vec![String::from("renamed the report")],
        open: Vec::new(),
        facts: vec![String::from("q3.md")],
        covers: covers.to_owned(),
    }
}

fn kept(session: &mut Vec<Value>, one: &Summary) {
    let entry = summary_entry(session, one, AT).expect("the summary is kept");
    session.push(entry);
}

/// `RUN-summary`: the entry is of its own type and holds one field for each
/// thing the summary keeps, and the last message it covers.
#[test]
fn a_summary_entry_holds_each_field_and_the_message_it_covers() {
    let entry = summary_entry(&turns(), &a_summary("a1", "a tidy report"), AT)
        .expect("the summary is kept");
    assert_eq!(entry["type"], "custom");
    assert_eq!(entry["customType"], SUMMARY);
    assert_eq!(entry["parentId"], "a2");
    assert_eq!(
        entry["data"],
        json!({
            "wants": "a tidy report",
            "decided": ["the report is q3.md"],
            "done": ["renamed the report"],
            "open": [],
            "facts": ["q3.md"],
            "covers": "a1",
        })
    );
}

/// `RUN-summary`: what is written reads back through the session file, and
/// the newest summary is the current one.
#[test]
fn the_newest_summary_is_the_current_one() {
    let mut files = MemoryFiles::new();
    let data = Path::new("/data");
    for entry in turns() {
        append(&mut files, data, 3, &entry).expect("the device takes it");
    }
    for one in [a_summary("a1", "first"), a_summary("a2", "second")] {
        let session = entries(&files, data, 3).expect("it reads");
        let entry = summary_entry(&session, &one, AT).expect("kept");
        append(&mut files, data, 3, &entry).expect("the device takes it");
    }
    let session = entries(&files, data, 3).expect("it reads");
    assert_eq!(summary(&session), Some(a_summary("a2", "second")));
}

/// `RUN-summary`: a reply that holds no text is not kept, and the previous
/// summary stands.
#[test]
fn a_summary_with_no_text_is_not_kept_and_the_previous_stands() {
    let mut session = turns();
    kept(&mut session, &a_summary("a1", "first"));
    let empty = Summary {
        wants: String::from("  "),
        decided: vec![String::new()],
        covers: String::from("a2"),
        ..Summary::default()
    };
    assert_eq!(summary_entry(&session, &empty, AT), Err(NotKept::Empty));
    assert_eq!(summary(&session), Some(a_summary("a1", "first")));
}

/// `RUN-summary`: a summary names a message of the session; one that names
/// none is not kept, and the reader passes over one written by hand.
#[test]
fn a_summary_must_name_a_message_of_the_session() {
    let mut session = turns();
    assert_eq!(
        summary_entry(&session, &a_summary("x9", "lost"), AT),
        Err(NotKept::Unknown(String::from("x9")))
    );
    kept(&mut session, &a_summary("a1", "first"));
    let mut by_hand = session.last().expect("one").clone();
    by_hand["data"]["covers"] = json!("x9");
    session.push(by_hand);
    session.push(json!({ "type": "custom", "customType": SUMMARY, "data": { "nonsense": 1 } }));
    assert_eq!(summary(&session), Some(a_summary("a1", "first")));
}

/// `RUN-summary`: a summary replaces its turns in a request, never in the
/// session; the session less its summaries is the session as the turns
/// wrote it, which a summary is made again from.
#[test]
fn a_summary_replaces_no_message_and_can_be_made_again_from_the_session() {
    let mut session = turns();
    kept(&mut session, &a_summary("a1", "first"));
    session.push(message("u3", "user", "and a date"));
    kept(&mut session, &a_summary("u3", "second"));
    let mut expected = turns();
    expected.push(message("u3", "user", "and a date"));
    assert_eq!(without_summaries(&session), expected);
    assert_eq!(summary(&without_summaries(&session)), None);
}

/// `RUN-summary`, `RUN-memory-card`: forgetting the card's memory hides every
/// earlier summary; the next one shows.
#[test]
fn forgetting_hides_every_earlier_summary() {
    let mut session = turns();
    kept(&mut session, &a_summary("a1", "first"));
    let forgot = forgotten_entry(&session, AT);
    session.push(forgot);
    assert_eq!(summary(&session), None);
    session.push(message("u3", "user", "and a date"));
    kept(&mut session, &a_summary("u3", "after"));
    assert_eq!(summary(&session), Some(a_summary("u3", "after")));
}

/// `RUN-summary`: a session written before summaries existed still reads,
/// and has no summary.
#[test]
fn a_session_written_before_summaries_existed_still_reads() {
    let files = MemoryFiles::new();
    let old = [
        r#"{"type":"session","version":3,"id":"card-5","cwd":"/work"}"#,
        r#"{"type":"message","id":"u1","message":{"role":"user","content":"tidy the notes"}}"#,
        r#"{"type":"message","id":"a1","message":{"role":"assistant","content":"done"}}"#,
    ];
    files.put(
        "/data/sessions/card-5.jsonl",
        old.join(
            "
",
        )
        .as_bytes(),
    );
    let session = entries(&files, Path::new("/data"), 5).expect("an old session reads");
    assert_eq!(session.len(), 3);
    assert_eq!(summary(&session), None);
    assert_eq!(without_summaries(&session), session);
}

/// A summary entry adds no line to the log a person reads.
#[test]
fn a_summary_entry_adds_no_log_line() {
    let mut session = turns();
    let before = log(&session, LIMITS.log_lines);
    kept(&mut session, &a_summary("a2", "first"));
    assert_eq!(log(&session, LIMITS.log_lines), before);
}
