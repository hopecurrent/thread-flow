// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! One run end to end through the real program: the `thread-flow-hub`
//! binary, started over a recorded model on the loopback address, takes a
//! new character card over the protocol, runs its character on rig inside the
//! program, asks the person before it writes a file, and reports the card
//! done. Nothing reaches the network but the loopback address.

mod common;

#[path = "common/replay.rs"]
mod replay;

#[path = "common/person.rs"]
mod person;

use common::Scratch;
use person::Desk;
use serde_json::{Value, json};

/// The program listens on `127.0.0.1` at the port given, and the test reaches it there
/// (`PROG-listen`).
#[test]
fn an_character_card_runs_on_rig_through_the_program_and_is_reported_done() {
    let scratch = Scratch::new("end-to-end");
    let data = scratch.join("data");
    let replies = vec![
        replay::reply(
            0,
            &replay::tool(
                "write",
                json!({ "path": "practice-note.md", "content": "A note from the practice model.\n" }),
            ),
        ),
        replay::reply(
            1,
            &replay::text("I wrote practice-note.md in the working folder."),
        ),
    ];
    let mut desk = Desk::open(scratch, replies);

    // The character asks before it changes a file.
    desk.intent(&json!({
        "kind": "settings",
        "op": { "kind": "update-character", "character": {
            "id": "character",
            "name": "character",
            "provider": "llamacpp",
            "model": "replay",
            "prompt": "Do the work.",
            "tools": ["write"],
            "permissions": [
                { "action": "call-ai", "permission": "alone" },
                { "action": "write-entry", "permission": "alone" },
                { "action": "change-file", "permission": "propose" },
            ],
            "enabled": true,
        }},
    }));

    let new = json!({
        "kind": "new-card",
        "what": "Write a practice note",
        "doer": "character",
        "waits_on": [],
        "request": "end-to-end-1",
    });
    desk.intent(&new);

    let asks = desk.card_once(|card| card["proposals"][0]["tool"] == "write");
    assert_eq!(
        desk.in_the_folder("practice-note.md"),
        None,
        "not before a yes"
    );
    desk.intent(&json!({
        "kind": "decide",
        "card": 0,
        "ask": asks["proposals"][0]["ask"],
        "decision": "allow",
    }));
    let done = desk.card_once(|card| card["state"] == "reported-done");

    assert_eq!(
        done["result"],
        "I wrote practice-note.md in the working folder."
    );
    assert_eq!(
        desk.in_the_folder("practice-note.md").as_deref(),
        Some("A note from the practice model.\n")
    );

    let session =
        std::fs::read_to_string(data.join("sessions/card-0.jsonl")).expect("the session's file");
    let entries: Vec<Value> = session
        .lines()
        .map(|line| serde_json::from_str(line).expect("an entry is JSON"))
        .collect();
    assert_eq!(entries[0]["type"], "session");
    assert_eq!(entries[0]["version"], 3);
    let roles: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry.pointer("/message/role").and_then(Value::as_str))
        .collect();
    assert_eq!(roles, ["user", "assistant", "toolResult", "assistant"]);
}
