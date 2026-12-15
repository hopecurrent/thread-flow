// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! One card from the person's first sentence to the end of its work
//! (`specs/11-weaves.md`, section 2.9), through the real program and the real
//! `stol`, with a tiny weave and a stand-in for the model on the loopback
//! address. The person talks to the card maker and adds the card, and
//! nothing else is clicked before its doer works.

mod common;

#[path = "common/replay.rs"]
mod replay;

#[path = "common/person.rs"]
mod person;

use common::Scratch;
use person::{Desk, coder, tiny_weave};
use serde_json::json;

const BODY: &str = "Write greeting.txt. It holds one line, hello. Done when the file is there.";

/// The card maker's turn: it settles the draft, says it has enough, and ends.
fn card_maker(weave: &str) -> Vec<String> {
    let draft = json!({
        "title": "Add a greeting",
        "brief": "The folder greets whoever opens it.",
        "needs": ["write code"],
        "weave": weave,
    });
    vec![
        replay::reply(0, &replay::tool("draft", draft)),
        replay::reply(1, &replay::tool("ready", json!({}))),
        replay::reply(2, &replay::text("That is enough to go on.")),
    ]
}

/// The doer's turn: it writes the file and says so.
fn doer() -> Vec<String> {
    let write = json!({"path": "greeting.txt", "content": "hello\n"});
    vec![
        replay::reply(3, &replay::tool("write", write)),
        replay::reply(4, &replay::text("I wrote greeting.txt.")),
    ]
}

fn desk(test: &str, weave: &str) -> Desk {
    let scratch = Scratch::new(test);
    tiny_weave(&scratch, "Add a greeting file", BODY);
    let mut desk = Desk::open(scratch, [card_maker(weave), doer()].concat());
    desk.settings(coder());
    desk.add_the_weave();
    desk
}

/// `WEAVE-first-send`, `WEAVE-first-task`: the card maker sends a change of
/// code through the weave. The weave hears the title and the brief, its
/// record finishes, and the doer starts by itself with the whole issue.
#[test]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn weave_first_one_card_goes_from_the_first_sentence_through_the_weave_to_its_doer() {
    let mut desk = desk("one-card", "tiny");
    desk.say("make the folder greet people");
    let draft =
        desk.card_once(|card| card["draft"]["ready"] == true && card["draft"]["thinking"] == false);

    desk.add_the_card();
    let done = desk.card_once(|card| card["state"] == "reported-done");

    assert_eq!(draft["first"]["name"], "Tiny");
    assert_eq!(draft["draft"]["suggestion"]["doer"]["name"], "Coder");
    let told = desk.asked(0);
    assert!(
        told.contains("- tiny (Tiny): Works a change out."),
        "{told}"
    );
    assert_eq!(
        desk.weave_heard(),
        Some(json!({
            "statement": "Add a greeting\n\nThe folder greets whoever opens it."
        }))
    );
    assert!(desk.asked(3).contains(BODY));
    assert_eq!(done["first"]["stands"], "through");
    assert_eq!(
        desk.in_the_folder("greeting.txt").as_deref(),
        Some("hello\n")
    );
}

/// `WEAVE-first-set`: the card maker sends a chore through no weave. The doer
/// starts when the card is added, and the weave hears nothing.
#[test]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn weave_first_one_card_that_needs_no_weave_goes_straight_to_its_doer() {
    let mut desk = desk("one-card-straight", "none");
    desk.say("write hello in greeting.txt");
    desk.card_once(|card| card["draft"]["ready"] == true && card["draft"]["thinking"] == false);

    desk.add_the_card();
    let done = desk.card_once(|card| card["state"] == "reported-done");

    assert_eq!((done.get("first"), desk.weave_heard()), (None, None));
    assert!(!desk.asked(3).contains(BODY));
}
