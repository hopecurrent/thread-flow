// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! One card from the person's first sentence to the end of its work
//! (`specs/11-weaves.md`, section 2.9), through the real program and the real
//! `stol`, with a tiny weave and a stand-in for the model on the loopback
//! address. The person talks to the card maker and adds the card; nothing
//! else is clicked until they accept the change.

mod common;

#[path = "common/replay.rs"]
mod replay;

#[path = "common/person.rs"]
mod person;

use common::{Scratch, git};
use person::{Desk, card_maker, coder, doer, sandboxed, tiny_weave};
use serde_json::json;

const BODY: &str = "Write greeting.txt. It holds one line, hello. Done when the file is there.";

fn desk(test: &str, weave: &str) -> Desk {
    let scratch = Scratch::new(test);
    tiny_weave(&scratch, "Add a greeting file", BODY);
    let replies = [card_maker(weave), doer()].concat();
    let mut desk = Desk::open_with(scratch, replies, &sandboxed());
    desk.settings(coder());
    desk.add_the_weave();
    desk
}

/// The same desk, holding a folder of its own from the first breath: the one
/// test whose card passes the folder's gate needs it.
fn desk_with_folder(test: &str, weave: &str) -> Desk {
    let scratch = Scratch::new(test);
    tiny_weave(&scratch, "Add a greeting file", BODY);
    let replies = [card_maker(weave), doer()].concat();
    let mut desk = Desk::open_with_folder(
        scratch,
        replies,
        &sandboxed(),
        &["grep", "-q", "hello", "greeting.txt"],
    );
    desk.settings(coder());
    desk.add_the_weave();
    desk
}

/// `WEAVE-first-send`, `WEAVE-first-task`: the card maker sends a change of
/// code through the weave. The weave hears the title and the brief, its
/// record finishes, and the doer starts by itself with the whole issue. Its
/// change passes the folder's gate, the person sees it, and their accept
/// puts it on their branch.
#[test]
#[ignore = "needs the binary cargo xtask stol fetches, in the data folder THREAD_FLOW_STOL_DATA names"]
fn weave_first_one_card_goes_from_the_first_sentence_through_the_weave_to_an_accepted_change() {
    let mut desk = desk_with_folder("one-card", "tiny");
    let code = desk.folder_path();
    desk.say("make the folder greet people");
    let draft =
        desk.card_once(|card| card["draft"]["ready"] == true && card["draft"]["thinking"] == false);

    desk.add_the_card();
    let ready = desk.card_once(|card| card["gate"]["outcome"] == "green");
    let before = git(&code, &["rev-list", "--count", "main"]);
    desk.intent(&json!({ "kind": "move", "card": 0, "action": "accept" }));
    desk.card_once(|card| card["state"] == "accepted");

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
    assert_eq!(ready["first"]["stands"], "through");
    let change = ready["change"]["text"].as_str().expect("the change");
    assert!(change.contains("+hello"), "{change}");
    assert_eq!(before, "1");
    assert_eq!(git(&code, &["show", "main:greeting.txt"]), "hello");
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
