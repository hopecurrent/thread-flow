// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `VOICE-window`, `VOICE-would`, and `ATTN-why`: a window names one primitive,
//! one card, one sentence, the shape of answer it wants, the entry a yes would
//! write, and what answering would unblock. Absent parts stay absent on the
//! wire, so a screen can tell a window that informs from one that writes.

use serde_json::{Value, json};
use thread_flow_protocol::{
    AttentionKind, AttentionRow, Change, ChangeKind, Primitive, Shape, Window,
};

/// A row that asks a decision, with both sentences the attention module owns.
fn asking_row() -> AttentionRow {
    AttentionRow {
        kind: AttentionKind::YesToAction,
        card: 7,
        rule: "ATTN-action".to_owned(),
        what: "Send the weekly note".to_owned(),
        ask: None,
        tool: None,
        summary: Some("about to send the weekly note. Go?".to_owned()),
        why: Some("This cannot be undone.".to_owned()),
        unblocks: 2,
        group: 7,
    }
}

#[test]
fn attention_why_round_trips_through_serde() {
    let row = asking_row();
    let json = serde_json::to_string(&row).expect("the row writes");
    let back: AttentionRow = serde_json::from_str(&json).expect("the row reads");
    assert_eq!(back, row);
    assert_eq!(back.why.as_deref(), Some("This cannot be undone."));
}

#[test]
fn attention_why_absent_stays_off_the_wire() {
    let mut row = asking_row();
    row.why = None;
    let value: Value = serde_json::to_value(&row).expect("the row writes");
    assert!(
        value.get("why").is_none(),
        "a row that informs carries no why: {value}"
    );
    let back: AttentionRow = serde_json::from_value(
        json!({ "kind": "yes-to-action", "card": 7, "rule": "ATTN-action",
            "what": "Send the weekly note", "unblocks": 2, "group": 7 }),
    )
    .expect("a row without why reads");
    assert_eq!(back.why, None);
}

#[test]
fn a_window_asking_a_yes_round_trips_through_serde() {
    let window = Window {
        primitive: Primitive::Confirm,
        card: Some(7),
        say: "C-7: about to send the weekly note. Go?".to_owned(),
        wants: Shape::YesNo,
        would: Some(Change {
            kind: ChangeKind::Action,
            text: "Send the weekly note.".to_owned(),
        }),
        why: Some("This cannot be undone.".to_owned()),
    };
    let json = serde_json::to_string(&window).expect("the window writes");
    let back: Window = serde_json::from_str(&json).expect("the window reads");
    assert_eq!(back, window);
}

#[test]
fn a_window_that_informs_carries_no_card_would_or_why() {
    let window = Window {
        primitive: Primitive::Defer,
        card: None,
        say: "nothing needs you".to_owned(),
        wants: Shape::Nothing,
        would: None,
        why: None,
    };
    let value: Value = serde_json::to_value(&window).expect("the window writes");
    for absent in ["card", "would", "why"] {
        assert!(
            value.get(absent).is_none(),
            "a window that informs carries no {absent}: {value}"
        );
    }
    assert_eq!(value["primitive"], json!("defer"));
    assert_eq!(value["wants"], json!("nothing"));
}

#[test]
fn the_primitive_set_is_closed_at_eight() {
    let all = [
        Primitive::Dump,
        Primitive::Stab,
        Primitive::Draft,
        Primitive::Confirm,
        Primitive::Verdict,
        Primitive::Constraint,
        Primitive::Recall,
        Primitive::Defer,
    ];
    assert_eq!(all.len(), 8);
    let names: Vec<String> = all
        .iter()
        .map(|p| serde_json::to_value(p).expect("a primitive writes"))
        .map(|v| v.as_str().expect("a primitive is a name").to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "dump",
            "stab",
            "draft",
            "confirm",
            "verdict",
            "constraint",
            "recall",
            "defer"
        ]
    );
}

#[test]
fn the_shape_set_is_closed_at_five() {
    let names: Vec<String> = [
        Shape::Nothing,
        Shape::YesNo,
        Shape::Correction,
        Shape::Value,
        Shape::Phrase,
    ]
    .iter()
    .map(|s| serde_json::to_value(s).expect("a shape writes"))
    .map(|v| v.as_str().expect("a shape is a name").to_owned())
    .collect();
    assert_eq!(
        names,
        ["nothing", "yes-no", "correction", "value", "phrase"]
    );
}

#[test]
fn the_change_kind_set_is_closed_at_four() {
    let names: Vec<String> = [
        ChangeKind::Settle,
        ChangeKind::Accept,
        ChangeKind::Action,
        ChangeKind::Rule,
    ]
    .iter()
    .map(|k| serde_json::to_value(k).expect("a change kind writes"))
    .map(|v| v.as_str().expect("a change kind is a name").to_owned())
    .collect();
    assert_eq!(names, ["settle", "accept", "action", "rule"]);
}
