// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The `SendToWeave` intent as the door takes it (`specs/11-weaves.md`,
//! `WEAVE-send-intent`): the card and the weave it names, and the size of the
//! weave's id the door checks (`protocol-bounded-sizes`).

use serde_json::{Value, json};
use thread_flow_protocol::{ErrorKind, Failed, Intent, NAME_BYTES, parse_intent};

/// The intent that sends card 7 to the weave `weave`.
fn send(weave: &str) -> Value {
    json!({ "kind": "send-to-weave", "card": 7, "weave": weave })
}

fn parse(value: &Value) -> Result<Intent, Failed> {
    parse_intent(value.to_string().as_bytes())
}

fn kind_of_error(value: &Value) -> ErrorKind {
    parse(value).expect_err("the intent is refused").error
}

#[test]
fn weave_send_intent_a_send_names_its_card_and_its_weave() {
    assert_eq!(
        parse(&send("tallier")).expect("the intent"),
        Intent::SendToWeave {
            card: 7,
            weave: String::from("tallier"),
        }
    );
}

#[test]
fn weave_send_intent_a_weave_id_of_exactly_the_limit_is_taken() {
    assert!(parse(&send(&"x".repeat(NAME_BYTES))).is_ok());
}

#[test]
fn weave_send_intent_an_empty_weave_id_is_refused() {
    assert_eq!(kind_of_error(&send("")), ErrorKind::BadIntent);
}

#[test]
fn weave_send_intent_a_weave_id_one_byte_past_the_limit_is_refused() {
    assert_eq!(
        kind_of_error(&send(&"x".repeat(NAME_BYTES + 1))),
        ErrorKind::BadIntent
    );
}
