// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The weave port's messages, sizes, and one error (`specs/11-weaves.md`,
//! `WEAVE-port`, `WEAVE-calls`, `WEAVE-bounds`, `WEAVE-timeout`,
//! `WEAVE-error`).

use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use thread_flow_ports::weave::{
    ANSWER_BYTES, BODY_BYTES, ERROR_BYTES, Fields, HEALTH_TEXT_BYTES, Health, ID_BYTES, KEY_BYTES,
    LONGEST_WAIT, Post, RECORDS_MOST, Reason, Record, Running, SHA256_BYTES, STATE_BYTES,
    WHY_BYTES, Weave, WeaveError, answer_fits, fields_fit, id_fits, records_fit, state_fits,
    written_fits,
};

fn fields(value: Value) -> Fields {
    value.as_object().expect("an object").clone()
}

/// Fields that are exactly `bytes` long as JSON: `{"a":"xxx"}`.
fn fields_of(bytes: usize) -> Fields {
    fields(json!({ "a": "x".repeat(bytes - 8) }))
}

fn health() -> Health {
    Health {
        build: String::from("0.1.0"),
        weavecode: String::from("0.1"),
        name: String::from("loop"),
        sha256: "a".repeat(SHA256_BYTES),
    }
}

fn record() -> Record {
    Record {
        id: String::from("1"),
        state: String::from("first"),
        since: UNIX_EPOCH,
        fields: fields(json!({ "words": "hello" })),
    }
}

fn reason_of(result: Result<(), WeaveError>) -> Option<Reason> {
    result.err().map(|error| error.reason())
}

/// `WEAVE-calls`: the port answers exactly six calls, and a value behind the
/// trait answers each. The stub here is the whole list: a seventh call would
/// not compile into it, and a missing one would not compile out of it.
#[test]
fn weave_calls_the_port_has_exactly_the_six_calls() {
    struct Six;
    impl Weave for Six {
        fn health(&self, _: &Running) -> Result<Health, WeaveError> {
            Ok(health())
        }
        fn weave(&self, _: &Running) -> Result<Vec<u8>, WeaveError> {
            Ok(b"{}".to_vec())
        }
        fn post(&self, _: &Running, post: &Post) -> Result<String, WeaveError> {
            Ok(post.key.clone())
        }
        fn record(&self, _: &Running, _: &str) -> Result<Record, WeaveError> {
            Ok(record())
        }
        fn patch(&self, _: &Running, _: &str, _: &Fields) -> Result<Record, WeaveError> {
            Ok(record())
        }
        fn records(&self, _: &Running, _: &str) -> Result<Vec<Record>, WeaveError> {
            Ok(vec![record()])
        }
    }
    let port: &dyn Weave = &Six;
    let at = Running::at("http://127.0.0.1:1", Some("WEAVE_TOKEN"));

    let answers = (
        port.health(&at),
        port.weave(&at),
        port.post(&at, &Post::to_start(Fields::new(), "k")),
        port.record(&at, "1"),
        port.patch(&at, "1", &Fields::new()),
        port.records(&at, "first"),
    );

    assert_eq!(
        answers,
        (
            Ok(health()),
            Ok(b"{}".to_vec()),
            Ok(String::from("k")),
            Ok(record()),
            Ok(record()),
            Ok(vec![record()]),
        )
    );
}

/// `WEAVE-token`: a call names the token's variable, never the token.
#[test]
fn weave_port_a_running_weave_is_an_address_and_a_variables_name() {
    let at = Running::at("http://127.0.0.1:3000", Some("WEAVE_TOKEN"));

    assert_eq!(
        (at.address.as_str(), at.token_variable.as_deref()),
        ("http://127.0.0.1:3000", Some("WEAVE_TOKEN"))
    );
}

/// `WEAVE-calls`: a post goes to the start, or to the state it names.
#[test]
fn weave_calls_a_post_names_a_state_or_none() {
    let record = fields(json!({ "words": "hello" }));

    let posts = (
        Post::to_start(record.clone(), "k1"),
        Post::to_state(record.clone(), "k2", "second"),
    );

    assert_eq!(
        posts,
        (
            Post {
                record: record.clone(),
                key: String::from("k1"),
                state: None
            },
            Post {
                record,
                key: String::from("k2"),
                state: Some(String::from("second"))
            },
        )
    );
}

/// `WEAVE-bounds`: the sizes are the ones the specification states.
#[test]
fn weave_bounds_the_sizes_are_the_stated_ones() {
    assert_eq!(
        (
            BODY_BYTES,
            ANSWER_BYTES,
            ID_BYTES,
            KEY_BYTES,
            STATE_BYTES,
            WHY_BYTES,
            HEALTH_TEXT_BYTES,
            SHA256_BYTES,
            RECORDS_MOST,
            ERROR_BYTES,
        ),
        (
            2_097_152, 2_097_152, 128, 128, 200, 500, 200, 64, 1_000, 2_000
        )
    );
}

/// `WEAVE-timeout`: the longest wait is ten seconds.
#[test]
fn weave_timeout_the_longest_wait_is_ten_seconds() {
    assert_eq!(LONGEST_WAIT, Duration::from_secs(10));
}

/// `WEAVE-bounds`: a text at its size fits, and one byte over fails as
/// `TooLarge`.
#[rstest::rstest]
#[case::id_at(reason_of(id_fits(&"i".repeat(ID_BYTES))), None)]
#[case::id_over(reason_of(id_fits(&"i".repeat(ID_BYTES + 1))), Some(Reason::TooLarge))]
#[case::state_at(reason_of(state_fits(&"s".repeat(STATE_BYTES))), None)]
#[case::state_over(reason_of(state_fits(&"s".repeat(STATE_BYTES + 1))), Some(Reason::TooLarge))]
#[case::fields_at(reason_of(fields_fit(&fields_of(BODY_BYTES))), None)]
#[case::fields_over(reason_of(fields_fit(&fields_of(BODY_BYTES + 1))), Some(Reason::TooLarge))]
#[case::written_at(reason_of(written_fits(&vec![b' '; BODY_BYTES])), None)]
#[case::written_over(reason_of(written_fits(&vec![b' '; BODY_BYTES + 1])), Some(Reason::TooLarge))]
#[case::answer_at(reason_of(answer_fits(ANSWER_BYTES)), None)]
#[case::answer_over(reason_of(answer_fits(ANSWER_BYTES + 1)), Some(Reason::TooLarge))]
fn weave_bounds_a_text_over_its_size_is_too_large(
    #[case] got: Option<Reason>,
    #[case] want: Option<Reason>,
) {
    assert_eq!(got, want);
}

/// `WEAVE-bounds`: each text of a health answer has its size.
#[rstest::rstest]
#[case::fits(health(), None)]
#[case::build(Health { build: "b".repeat(HEALTH_TEXT_BYTES + 1), ..health() }, Some(Reason::TooLarge))]
#[case::weavecode(Health { weavecode: "v".repeat(HEALTH_TEXT_BYTES + 1), ..health() }, Some(Reason::TooLarge))]
#[case::name(Health { name: "n".repeat(HEALTH_TEXT_BYTES + 1), ..health() }, Some(Reason::TooLarge))]
#[case::sha256(Health { sha256: "a".repeat(SHA256_BYTES + 1), ..health() }, Some(Reason::TooLarge))]
fn weave_bounds_a_health_answer_holds_texts_within_their_sizes(
    #[case] health: Health,
    #[case] want: Option<Reason>,
) {
    assert_eq!(reason_of(health.fits()), want);
}

/// `WEAVE-bounds`, `WEAVE-key`: each part of a post has its size, and a key
/// a running weave cannot read is refused before it is sent.
#[rstest::rstest]
#[case::fits(Post::to_state(Fields::new(), &"k".repeat(KEY_BYTES), &"s".repeat(STATE_BYTES)), None)]
#[case::key(Post::to_start(Fields::new(), &"k".repeat(KEY_BYTES + 1)), Some(Reason::TooLarge))]
#[case::state(Post::to_state(Fields::new(), "k", &"s".repeat(STATE_BYTES + 1)), Some(Reason::TooLarge))]
#[case::record(Post::to_start(fields_of(BODY_BYTES + 1), "k"), Some(Reason::TooLarge))]
#[case::key_not_ascii(Post::to_start(Fields::new(), "clé"), Some(Reason::Refused))]
#[case::key_control(Post::to_start(Fields::new(), "a\nb"), Some(Reason::Refused))]
fn weave_bounds_a_post_holds_parts_within_their_sizes(
    #[case] post: Post,
    #[case] want: Option<Reason>,
) {
    assert_eq!(reason_of(post.fits()), want);
}

/// `WEAVE-bounds`: each part of a record has its size.
#[rstest::rstest]
#[case::fits(record(), None)]
#[case::id(Record { id: "i".repeat(ID_BYTES + 1), ..record() }, Some(Reason::TooLarge))]
#[case::state(Record { state: "s".repeat(STATE_BYTES + 1), ..record() }, Some(Reason::TooLarge))]
#[case::fields(Record { fields: fields_of(BODY_BYTES + 1), ..record() }, Some(Reason::TooLarge))]
fn weave_bounds_a_record_holds_parts_within_their_sizes(
    #[case] record: Record,
    #[case] want: Option<Reason>,
) {
    assert_eq!(reason_of(record.fits()), want);
}

/// `WEAVE-bounds`: the records of one state are at most 1,000, each within
/// its sizes, and together within one answer.
#[rstest::rstest]
#[case::at(vec![record(); RECORDS_MOST], None)]
#[case::over(vec![record(); RECORDS_MOST + 1], Some(Reason::TooLarge))]
#[case::one_over(vec![Record { id: "i".repeat(ID_BYTES + 1), ..record() }], Some(Reason::TooLarge))]
#[case::together(vec![Record { fields: fields_of(BODY_BYTES / 2 + 1), ..record() }; 2], Some(Reason::TooLarge))]
fn weave_bounds_the_records_of_one_state_have_a_largest_size(
    #[case] records: Vec<Record>,
    #[case] want: Option<Reason>,
) {
    assert_eq!(reason_of(records_fit(&records)), want);
}

/// `WEAVE-error`: the reasons are exactly the ten the specification lists,
/// each under its own word.
#[test]
fn weave_error_the_reasons_are_the_ten_listed() {
    let words: Vec<String> = Reason::ALL.iter().map(ToString::to_string).collect();

    assert_eq!(
        words,
        [
            "NoToken",
            "Unreachable",
            "TimedOut",
            "Unauthorized",
            "NotHeld",
            "NoSuchState",
            "Busy",
            "Refused",
            "TooLarge",
            "Unreadable",
        ]
    );
}

/// `WEAVE-error`: an error holds one reason and its text.
#[test]
fn weave_error_an_error_holds_one_reason_and_a_text() {
    let error = WeaveError::new(Reason::NotHeld, "no record is held under \"7\"");

    assert_eq!(
        (error.reason(), error.text(), error.to_string().as_str()),
        (
            Reason::NotHeld,
            "no record is held under \"7\"",
            "NotHeld: no record is held under \"7\""
        )
    );
}

/// `WEAVE-error`: a text is at most 2,000 bytes, cut at a whole character,
/// and holds no control character.
#[rstest::rstest]
#[case::at("x".repeat(ERROR_BYTES), "x".repeat(ERROR_BYTES))]
#[case::over("x".repeat(ERROR_BYTES + 1), "x".repeat(ERROR_BYTES))]
#[case::whole_character(format!("{}é", "x".repeat(ERROR_BYTES - 1)), "x".repeat(ERROR_BYTES - 1))]
#[case::control(String::from("a\nb\u{1b}c\u{7f}d"), String::from("a b c d"))]
fn weave_error_a_text_is_bounded_and_holds_no_control_character(
    #[case] text: String,
    #[case] want: String,
) {
    assert_eq!(WeaveError::new(Reason::Refused, &text).text(), want);
}
