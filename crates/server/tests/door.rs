// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The core in this process, behind its door, as the desktop shell holds it:
//! the composition root opened with no listener, intents handed in, and the
//! views read back, each to the screen it answers (`CORE-door`,
//! `CORE-screen`).

mod common;

use common::Scratch;
use serde_json::Value;
use std::time::Duration;
use thread_flow_protocol::{DoerChoice, Intent, ViewRef};
use thread_flow_server::args::Options;
use thread_flow_server::http::Sent;
use thread_flow_server::log::FileSlot;
use thread_flow_server::run::{self, Door};
use tokio::sync::broadcast::Receiver;

/// The core opened in a fresh data folder, with no model and no listener.
fn door(test: &str) -> (Scratch, Door) {
    let scratch = Scratch::new(test);
    let mut options = Options::with_defaults(scratch.join("data"));
    options.folder = Some(scratch.join("work"));
    options.token = Some(String::from("a-door-test-token-0123456789abcdef"));
    let door = run::open(&options, &FileSlot::default()).expect("the core opens");
    (scratch, door)
}

/// The next view on `views`, waiting a few seconds at most.
fn next(door: &Door, views: &mut Receiver<Sent>) -> Sent {
    door.runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(5), views.recv())
            .await
            .expect("a view came in time")
            .expect("the views are still going")
    })
}

/// The next view on `views` of `kind`, as JSON, skipping the others.
fn next_of(door: &Door, views: &mut Receiver<Sent>, kind: &str) -> (Option<String>, Value) {
    loop {
        let sent = next(door, views);
        let view: Value = serde_json::from_str(&sent.view).expect("a view is JSON");
        if view["kind"] == kind {
            return (sent.screen, view);
        }
    }
}

fn show_list() -> Intent {
    Intent::Show {
        view: ViewRef::List,
    }
}

/// A view is one screen's whole content, as a snapshot (`CORE-whole`).
#[test]
fn a_shown_screen_is_answered_with_its_view() {
    let (_scratch, door) = door("door-show");
    let mut views = door.views();
    assert!(door.send(show_list(), Some(String::from("page-1"))));
    let (_, view) = next_of(&door, &mut views, "list");
    assert_eq!(view["cards"], Value::Array(Vec::new()));
    door.close();
}

/// The wrapper carries the door asynchronously, and the answer travels back to the
/// screen that asked (`CORE-async`).
#[test]
fn the_answer_goes_to_the_screen_that_asked() {
    let (_scratch, door) = door("door-screen");
    let mut views = door.views();
    door.send(show_list(), Some(String::from("page-1")));
    let (screen, _) = next_of(&door, &mut views, "list");
    assert_eq!(screen.as_deref(), Some("page-1"));
    door.close();
}

#[test]
fn a_new_card_is_on_the_list() {
    let (_scratch, door) = door("door-new-card");
    let mut views = door.views();
    door.send(
        Intent::NewCard {
            what: String::from("Water the plants"),
            doer: DoerChoice::Person,
            waits_on: Vec::new(),
            request: String::from("door-1"),
        },
        Some(String::from("page-1")),
    );
    let (_, went) = next_of(&door, &mut views, "go");
    assert_eq!(went["view"]["number"], 0);
    door.send(show_list(), Some(String::from("page-1")));
    let (_, view) = next_of(&door, &mut views, "list");
    assert_eq!(view["cards"][0]["what"], "Water the plants");
    door.close();
}

#[test]
fn a_closed_door_takes_no_intent() {
    let (_scratch, door) = door("door-closed");
    door.close();
    assert!(!door.send(show_list(), None));
}

#[test]
fn closing_twice_is_closing_once() {
    let (_scratch, door) = door("door-twice");
    door.close();
    door.close();
    assert!(!door.send(show_list(), None));
}
