// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card's memory in its session (`src/card_memory.rs`;
//! `specs/03-service.md`, `RUN-memory-card`): the entry's fields, writing one
//! and reading them back, the bound of 50 with the oldest out first, what an
//! entry never holds, forgetting, and a session written before memory existed.

use serde_json::{Value, json};
use std::path::Path;
use thread_flow_ports::knowledge::Lines;
use thread_flow_protocol::LIMITS;
use thread_flow_service::card_memory::{
    FORGOTTEN, Found, FoundBy, Layer, MEMORY, MEMORY_MOST, Pointer, Refused, forgotten_entry,
    memory, memory_entry, since_forgotten,
};
use thread_flow_service::fakes::MemoryFiles;
use thread_flow_service::sessions::{append, entries, log};

const AT: &str = "2026-12-18T12:00:00Z";

fn found(path: &str, by: FoundBy) -> Found {
    Found {
        layer: Layer::Card,
        pointer: Pointer {
            base: String::from("own-words"),
            folder: String::from("docs"),
            path: path.to_owned(),
            rev: String::from("abc123"),
            lines: Lines::new(3, 9),
        },
        by,
        query: String::from("how does a weave rest"),
        turn: String::from("u1"),
    }
}

fn written(session: &mut Vec<Value>, one: &Found) {
    let entry = memory_entry(session, one, &[], AT).expect("the entry is allowed");
    session.push(entry);
}

fn user(id: &str, text: &str) -> Value {
    json!({
        "type": "message",
        "id": id,
        "parentId": null,
        "timestamp": "2026-12-18T12:00:00.000Z",
        "message": { "role": "user", "content": text },
    })
}

/// `RUN-memory-card`: the entry holds its layer, the pointer's base, folder,
/// path, revision and lines, what found it, the query, and the turn, in pi's
/// custom form.
#[test]
fn a_memory_entry_holds_the_layer_pointer_finder_query_and_turn() {
    let entry = memory_entry(&[], &found("guide.md", FoundBy::LookUp), &[], AT)
        .expect("the entry is allowed");
    assert_eq!(entry["type"], "custom");
    assert_eq!(entry["customType"], MEMORY);
    assert_eq!(entry["timestamp"], AT);
    assert_eq!(
        entry["data"],
        json!({
            "layer": "card",
            "pointer": {
                "base": "own-words",
                "folder": "docs",
                "path": "guide.md",
                "rev": "abc123",
                "lines": { "start": 3, "end": 9 },
            },
            "by": "look-up",
            "query": "how does a weave rest",
            "turn": "u1",
        })
    );
}

/// `RUN-memory-card`: the three ways a passage is found are named as
/// documented.
#[test]
fn what_found_a_passage_is_look_up_push_or_the_background_search() {
    let named = |by| serde_json::to_value(by).expect("it serializes");
    assert_eq!(named(FoundBy::LookUp), "look-up");
    assert_eq!(named(FoundBy::Push), "push");
    assert_eq!(named(FoundBy::Search), "search");
}

/// `RUN-memory-card`: an entry never holds the passage's text.
#[test]
fn a_memory_entry_holds_no_text_of_the_passage() {
    let entry = memory_entry(&[], &found("guide.md", FoundBy::Push), &[], AT)
        .expect("the entry is allowed");
    let data = entry["data"].as_object().expect("data is an object");
    let mut keys: Vec<&str> = data.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["by", "layer", "pointer", "query", "turn"]);
}

/// `RUN-memory-card`: what is written reads back, oldest first, through the
/// session file.
#[test]
fn memory_reads_back_what_was_written_oldest_first() {
    let mut files = MemoryFiles::new();
    let data = Path::new("/data");
    let first = found("a.md", FoundBy::LookUp);
    let second = found("b.md", FoundBy::Search);
    for one in [&first, &second] {
        let session = entries(&files, data, 3).expect("it reads");
        let entry = memory_entry(&session, one, &[], AT).expect("allowed");
        append(&mut files, data, 3, &entry).expect("the device takes it");
    }
    let session = entries(&files, data, 3).expect("it reads");
    assert_eq!(memory(&session), vec![first, second]);
}

/// `RUN-memory-card`: a card holds at most 50 entries; a new one past that
/// puts out the oldest.
#[test]
fn a_card_holds_at_most_fifty_and_the_oldest_goes_out_first() {
    assert_eq!(MEMORY_MOST, 50);
    let mut session = Vec::new();
    for n in 0..=MEMORY_MOST {
        written(&mut session, &found(&format!("{n}.md"), FoundBy::Push));
    }
    let held = memory(&session);
    assert_eq!(held.len(), MEMORY_MOST);
    assert_eq!(held.first().expect("one").pointer.path, "1.md");
    assert_eq!(held.last().expect("one").pointer.path, "50.md");
}

/// `RUN-memory-card`, `KB-deny`: a key, a `.env` or a `*.pem` file, or a path
/// on the base's denial list is refused, whatever the list holds.
#[test]
fn a_denied_path_is_refused() {
    for path in [
        ".env",
        "app/.env",
        "certs/server.pem",
        "keys/id_rsa",
        "a.key",
    ] {
        assert_eq!(
            memory_entry(&[], &found(path, FoundBy::Push), &[], AT),
            Err(Refused::Denied(path.to_owned())),
            "{path}"
        );
    }
    let deny = [String::from("secret/**")];
    assert_eq!(
        memory_entry(&[], &found("secret/plan.md", FoundBy::Push), &deny, AT),
        Err(Refused::Denied(String::from("secret/plan.md")))
    );
}

/// `RUN-memory-card`, `C-ai-unlinkable`: a path on the device is refused; a
/// pointer's path is relative to its folder.
#[test]
fn a_path_on_the_device_is_refused() {
    for path in [
        "/home/someone/a.md",
        "C:\\work\\a.md",
        "~/a.md",
        "../outside.md",
        "docs/../../a.md",
    ] {
        assert_eq!(
            memory_entry(&[], &found(path, FoundBy::LookUp), &[], AT),
            Err(Refused::DevicePath(path.to_owned())),
            "{path}"
        );
    }
}

/// `RUN-memory-card`: an entry written by hand that holds a denied path or a
/// path on the device is left out of the memory a request uses.
#[test]
fn the_reader_leaves_out_an_entry_the_writer_would_refuse() {
    let mut session = Vec::new();
    written(&mut session, &found("a.md", FoundBy::Push));
    let mut by_hand = session.first().expect("one").clone();
    by_hand["data"]["pointer"]["path"] = json!("keys/server.pem");
    session.push(by_hand);
    let mut on_device = session.first().expect("one").clone();
    on_device["data"]["pointer"]["path"] = json!("/root/a.md");
    session.push(on_device);
    session.push(json!({ "type": "custom", "customType": MEMORY, "data": { "nonsense": 1 } }));
    assert_eq!(memory(&session), vec![found("a.md", FoundBy::Push)]);
}

/// `RUN-memory-card`: forgetting writes an entry that hides every earlier
/// memory entry; what is found after shows again.
#[test]
fn forgetting_hides_every_earlier_entry() {
    let mut session = Vec::new();
    written(&mut session, &found("a.md", FoundBy::Push));
    let forgot = forgotten_entry(&session, AT);
    assert_eq!(forgot["customType"], FORGOTTEN);
    session.push(forgot);
    assert_eq!(memory(&session), Vec::<Found>::new());
    assert!(since_forgotten(&session).is_empty());
    written(&mut session, &found("b.md", FoundBy::Search));
    assert_eq!(memory(&session), vec![found("b.md", FoundBy::Search)]);
    assert_eq!(since_forgotten(&session).len(), 1);
}

/// `RUN-memory-card`: a session written before the card's memory existed
/// still reads, and holds no memory.
#[test]
fn a_session_written_before_memory_existed_still_reads() {
    let files = MemoryFiles::new();
    files.put(
        "/data/sessions/card-3.jsonl",
        concat!(
            r#"{"type":"session","version":3,"id":"card-3","timestamp":"2026-11-21T12:00:00Z","cwd":"/work"}"#,
            "\n",
            r#"{"type":"message","id":"u1","parentId":null,"timestamp":"2026-11-21T12:00:00.000Z","message":{"role":"user","content":"go"}}"#,
            "\n",
            r#"{"type":"custom","customType":"thread-flow-question","data":{"question":"which file?"},"id":"q0000002","parentId":"u1","timestamp":"2026-11-21T12:00:01Z"}"#,
            "\n",
            r#"{"type":"custom","customType":"thread-flow-fault","data":{"part":"host","text":"it stopped"},"id":"f0000003","parentId":"q0000002","timestamp":"2026-11-21T12:00:02Z"}"#,
            "\n",
        )
        .as_bytes(),
    );
    let session = entries(&files, Path::new("/data"), 3).expect("an old session reads");
    assert_eq!(session.len(), 4);
    assert_eq!(memory(&session), Vec::<Found>::new());
    assert_eq!(since_forgotten(&session).len(), 4);
}

/// Memory entries add no line to the log a person reads, and hang on the
/// session's last entry as pi's custom entries do.
#[test]
fn a_memory_entry_hangs_on_the_last_entry_and_adds_no_log_line() {
    let mut session = vec![user("u1", "go")];
    written(&mut session, &found("a.md", FoundBy::LookUp));
    let entry = session.last().expect("one");
    assert_eq!(entry["parentId"], "u1");
    assert_eq!(entry["id"], "m0000001");
    assert_eq!(log(&session, LIMITS.log_lines).0.len(), 1);
}
