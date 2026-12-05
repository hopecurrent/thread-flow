// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `ATTN-why`: an attention row carries a clause naming what answering would
//! unblock, and a row that informs without asking carries none.

use serde_json::{Value, json};
use thread_flow_protocol::{AttentionKind, AttentionRow};

/// A row that asks a decision, with the clause that says what answering frees.
fn asking() -> AttentionRow {
    AttentionRow {
        kind: AttentionKind::YesToAction,
        card: 7,
        rule: "ATTN-action".to_owned(),
        what: "send the invoice".to_owned(),
        ask: Some("ask-1".to_owned()),
        tool: Some("mail".to_owned()),
        summary: Some("send invoice 42 to Ana".to_owned()),
        why: Some("3 cards wait on this card".to_owned()),
        unblocks: 3,
        group: 7,
    }
}

#[test]
fn attention_why_the_asking_row_keeps_its_clause_through_json() {
    let row = asking();
    let text = serde_json::to_string(&row).expect("the row is written");
    let value: Value = serde_json::from_str(&text).expect("the row is json");
    assert_eq!(
        value.get("why").and_then(Value::as_str),
        Some("3 cards wait on this card"),
        "the clause is in the json"
    );
    let back: AttentionRow = serde_json::from_str(&text).expect("the row is read");
    assert_eq!(back, row, "the clause comes back with the row");
}

#[test]
fn attention_why_the_informing_row_writes_no_clause() {
    let row = AttentionRow {
        why: None,
        ..asking()
    };
    let value = serde_json::to_value(&row).expect("the row is written");
    assert!(
        value.get("why").is_none(),
        "a row that only informs writes no why"
    );
    let back: AttentionRow = serde_json::from_value(json!({
        "kind": "yes-to-action",
        "card": 7,
        "rule": "ATTN-action",
        "what": "send the invoice",
        "ask": "ask-1",
        "tool": "mail",
        "summary": "send invoice 42 to Ana",
        "unblocks": 3,
        "group": 7,
    }))
    .expect("a row without the clause is read");
    assert_eq!(back.why, None, "a missing why reads as none");
}
