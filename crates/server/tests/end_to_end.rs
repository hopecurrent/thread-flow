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
use std::path::Path;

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
    // The model is on the device, so the program loaded it as it started.
    assert_eq!(desk.warmed(), 1);
}

/// Every file under `folder` that holds `words`, by its name.
fn holding(folder: &Path, words: &str) -> Vec<String> {
    std::fs::read_dir(folder)
        .expect("the folder is read")
        .map(|entry| entry.expect("an entry").path())
        .flat_map(|path| {
            if path.is_dir() {
                return holding(&path, words);
            }
            let bytes = std::fs::read(&path).expect("the file is read");
            let held = bytes
                .windows(words.len())
                .any(|some| some == words.as_bytes());
            held.then(|| path.display().to_string())
                .into_iter()
                .collect()
        })
        .collect()
}

/// `PROG-env-file`: the model is asked with the key of the file `env`; and
/// with every log, the network and a tape kept, the key is in no view and in
/// no file but its own. The key is made up, and the model is on the loopback
/// address.
#[test]
fn prog_env_file_the_key_in_the_env_file_is_used_and_is_written_nowhere_else() {
    const KEY: &str = "made-up-key-5d1f";
    let scratch = Scratch::new("end-to-end-env-file");
    let root = scratch.path().to_path_buf();
    let file = common::env_file(
        &scratch.join("data"),
        &format!("# the practice model\nPRACTICE_KEY={KEY}\n"),
    );
    let words = "--network --tape --character Practice --model practice/replay"
        .split(' ')
        .map(String::from)
        .collect::<Vec<_>>();
    let replies = vec![replay::reply(0, &replay::text("It is done."))];
    let mut desk = Desk::open_with(scratch, replies, &words);
    desk.settings(json!({ "kind": "add-provider", "profile": {
        "id": "practice",
        "label": "Practice",
        "baseUrl": format!("http://127.0.0.1:{}/v1", desk.model_port()),
        "keyEnv": ["PRACTICE_KEY"],
        "baseEnv": [],
        "models": [],
        "hosted": true,
        "enabled": true,
    } }));
    desk.settings(json!({
        "kind": "clone-character",
        "template": "assistant",
        "id": "practice",
        "name": "Practice",
        "provider": "practice",
        "model": "replay",
    }));
    desk.intent(&json!({
        "kind": "new-card",
        "what": "Say that it is done",
        "doer": "character",
        "waits_on": [],
        "request": "env-file-1",
    }));

    let card = desk.card_once(|card| card["state"] == "reported-done");
    let settings = desk.view_once(&json!({ "kind": "settings" }), &|_| true);

    assert_eq!(desk.keys(), [format!("Bearer {KEY}")]);
    assert!(!format!("{card}{settings}").contains(KEY));
    assert!(
        !holding(&root.join("data/tapes"), "PRACTICE_KEY").is_empty(),
        "the tape was kept"
    );
    assert_eq!(holding(&root, KEY), [file.display().to_string()]);
}
