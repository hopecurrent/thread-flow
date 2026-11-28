// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `protocol-bounded-sizes`: a pick-doer intent's character name is one the
//! doers list can carry, from one byte to [`NAME_BYTES`] and no more, refused
//! at the door as [`ErrorKind::BadIntent`].

use serde_json::{Value, json};
use thread_flow_protocol::{ErrorKind, Intent, NAME_BYTES, parse_intent};

/// The intent that picks `name` as the doer of card 1.
fn pick(name: &str) -> Value {
    json!({
        "kind": "pick-doer",
        "card": 1,
        "doer": { "kind": "character", "name": name },
    })
}

fn parse(value: &Value) -> Result<Intent, thread_flow_protocol::Failed> {
    parse_intent(value.to_string().as_bytes())
}

fn kind_of_error(value: &Value) -> ErrorKind {
    parse(value).expect_err("the intent is refused").error
}

#[test]
fn a_character_name_of_one_byte_is_taken() {
    assert!(parse(&pick("x")).is_ok());
}

#[test]
fn a_character_name_of_exactly_the_limit_is_taken() {
    assert!(parse(&pick(&"x".repeat(NAME_BYTES))).is_ok());
}

#[test]
fn an_empty_character_name_is_refused() {
    assert_eq!(kind_of_error(&pick("")), ErrorKind::BadIntent);
}

#[test]
fn a_character_name_one_byte_past_the_limit_is_refused() {
    assert_eq!(
        kind_of_error(&pick(&"x".repeat(NAME_BYTES + 1))),
        ErrorKind::BadIntent
    );
}
