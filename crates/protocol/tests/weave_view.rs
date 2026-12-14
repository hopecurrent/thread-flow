// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The `Weave` view and how it is asked for (`specs/11-weaves.md`,
//! `WEAVE-view`, `WEAVE-view-bounds`, `WEAVE-view-trouble`): the JSON each
//! keeps, and the sizes the door checks (`protocol-bounded-sizes`).

use serde_json::{Value, json};
use thread_flow_protocol::{
    ErrorKind, Failed, Intent, NAME_BYTES, RestName, View, ViewRef, WeaveRecordRow, WeaveStateRow,
    WeaveView, parse_intent,
};

/// The intent that shows the weave `id`.
fn show(id: &str) -> Value {
    json!({ "kind": "show", "view": { "kind": "weave", "id": id } })
}

fn parse(value: &Value) -> Result<Intent, Failed> {
    parse_intent(value.to_string().as_bytes())
}

fn kind_of_error(value: &Value) -> ErrorKind {
    parse(value).expect_err("the intent is refused").error
}

fn as_json(view: &View) -> Value {
    serde_json::to_value(view).expect("the view as JSON")
}

fn from_json(value: Value) -> View {
    serde_json::from_value(value).expect("a view")
}

fn answered() -> View {
    View::Weave(Box::new(WeaveView {
        id: String::from("tallier"),
        name: String::from("The tallier"),
        why: Some(String::from("turns a murmur into a tally")),
        start: Some(String::from("murmur")),
        states: vec![
            WeaveStateRow {
                name: String::from("murmur"),
                why: Some(String::from("a murmur waits")),
                rest: None,
                records: vec![WeaveRecordRow {
                    id: String::from("7"),
                    since: String::from("2026-11-21T12:00:00Z"),
                }],
                more: true,
            },
            WeaveStateRow {
                name: String::from("tally"),
                why: None,
                rest: Some(RestName::Finished),
                records: Vec::new(),
                more: false,
            },
        ],
        trouble: None,
        fault: None,
    }))
}

fn answered_json() -> Value {
    json!({
        "kind": "weave",
        "id": "tallier",
        "name": "The tallier",
        "why": "turns a murmur into a tally",
        "start": "murmur",
        "states": [
            {
                "name": "murmur",
                "why": "a murmur waits",
                "records": [{ "id": "7", "since": "2026-11-21T12:00:00Z" }],
                "more": true,
            },
            { "name": "tally", "rest": "finished", "records": [], "more": false },
        ],
    })
}

fn troubled() -> View {
    View::Weave(Box::new(WeaveView {
        id: String::from("tallier"),
        name: String::from("The tallier"),
        why: None,
        start: None,
        states: Vec::new(),
        trouble: Some(String::from("TimedOut: no answer")),
        fault: None,
    }))
}

fn troubled_json() -> Value {
    json!({
        "kind": "weave",
        "id": "tallier",
        "name": "The tallier",
        "states": [],
        "trouble": "TimedOut: no answer",
    })
}

#[test]
fn weave_view_a_show_of_a_weave_names_it_by_its_id() {
    assert_eq!(
        parse(&show("tallier")).expect("the intent"),
        Intent::Show {
            view: ViewRef::Weave {
                id: String::from("tallier")
            }
        }
    );
}

#[test]
fn weave_view_a_weaves_view_ref_keeps_its_tag() {
    assert_eq!(
        serde_json::to_value(ViewRef::Weave {
            id: String::from("tallier")
        })
        .expect("the ref as JSON"),
        json!({ "kind": "weave", "id": "tallier" })
    );
}

#[test]
fn weave_view_a_weave_id_of_exactly_the_limit_is_taken() {
    assert!(parse(&show(&"x".repeat(NAME_BYTES))).is_ok());
}

#[test]
fn weave_view_an_empty_weave_id_is_refused() {
    assert_eq!(kind_of_error(&show("")), ErrorKind::BadIntent);
}

#[test]
fn weave_view_a_weave_id_one_byte_past_the_limit_is_refused() {
    assert_eq!(
        kind_of_error(&show(&"x".repeat(NAME_BYTES + 1))),
        ErrorKind::BadIntent
    );
}

#[test]
fn weave_view_the_view_is_written_with_its_tag_and_no_field_that_is_none() {
    assert_eq!(as_json(&answered()), answered_json());
}

#[test]
fn weave_view_the_view_is_read_back_as_it_was_written() {
    assert_eq!(from_json(answered_json()), answered());
}

#[test]
fn weave_view_trouble_the_view_is_written_with_the_reason_and_no_state() {
    assert_eq!(as_json(&troubled()), troubled_json());
}

#[test]
fn weave_view_trouble_the_view_is_read_back_as_it_was_written() {
    assert_eq!(from_json(troubled_json()), troubled());
}

#[test]
fn weave_view_each_kind_of_rest_is_the_weaves_own_word() {
    let kinds = [
        RestName::Finished,
        RestName::Failed,
        RestName::Returned,
        RestName::Forwarded,
    ];

    let words = kinds.map(|rest| serde_json::to_value(rest).expect("the word"));

    assert_eq!(
        words,
        [
            json!("finished"),
            json!("failed"),
            json!("returned"),
            json!("forwarded")
        ]
    );
}

#[test]
fn weave_view_a_weave_the_person_has_not_added_has_its_own_error() {
    assert_eq!(
        serde_json::to_value(ErrorKind::NoSuchWeave).expect("the word"),
        json!("no-such-weave")
    );
}
