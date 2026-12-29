// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card's work in a folder the person just added, from their first
//! sentence to the accepted change (`FOLD-place`, `GATE-run`, `MERGE-once`):
//! the real program in the sandbox the app gives it, a real repository, and a
//! stand-in for the model.

mod common;

#[path = "common/replay.rs"]
mod replay;

#[path = "common/person.rs"]
mod person;

use common::{Scratch, git};
use person::{Desk, card_maker, coder, doer, sandboxed};
use serde_json::json;

/// `FOLD-place`: a folder added with no place of its own for the cards hosts
/// them all the same. The work waits there, the person sees it and its gate,
/// and only their accept puts it on their branch.
#[test]
fn fold_place_work_in_a_folder_just_added_lands_on_the_persons_accept() {
    let scratch = Scratch::new("accept");
    let replies = [card_maker("none"), doer()].concat();
    let mut desk = Desk::open_with_folder(
        scratch,
        replies,
        &sandboxed(),
        &["grep", "-q", "hello", "greeting.txt"],
    );
    desk.settings(coder());
    let code = desk.folder_path();
    desk.say("make the folder greet people");
    desk.card_once(|card| card["draft"]["ready"] == true && card["draft"]["thinking"] == false);

    desk.add_the_card();
    let ready = desk.card_once(|card| card["gate"].is_object());

    assert_eq!(ready["gate"]["outcome"], "green", "{ready:#}");
    let change = ready["change"]["text"].as_str().expect("the change");
    assert!(change.contains("+hello"), "{change}");
    let moves = ready["actions"].as_array().expect("the moves");
    assert!(moves.contains(&json!("accept")), "{ready:#}");
    assert_eq!(git(&code, &["status", "--porcelain"]), "");
    assert_eq!(git(&code, &["rev-list", "--count", "main"]), "1");

    desk.intent(&json!({ "kind": "move", "card": 0, "action": "accept" }));
    let accepted = desk.card_once(|card| card["state"] == "accepted");

    assert!(accepted.get("change").is_none(), "{accepted:#}");
    assert_eq!(git(&code, &["show", "main:greeting.txt"]), "hello");
    assert!(code.join("greeting.txt").is_file());
}
