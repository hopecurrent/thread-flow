// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails with a panic and an expect (ADR 0016)"
)]

//! Reading a weave (`WEAVE-read`, `WEAVE-read-rest`, `WEAVE-read-refuse`,
//! `WEAVE-property`). Every state's name here is made up for these tests and
//! is the name of no weave's state (`WEAVE-no-names`).

use proptest::prelude::*;
use rstest::rstest;
use serde_json::Value;
use thread_flow_service::weave_reading::{
    NameFault, Place, Reading, Refused, Rest, STATE_NAME_BYTES, STATES, WEAVE_BYTES, WHY_BYTES,
    WhyFault, read,
};

/// A weave that says `why` and `rests`, with keys reading does not know.
const SAID: &str = r#"{
  "weavecode": 0.1,
  "$schema": "elsewhere",
  "why": "A thing is weighed, then kept or handed back.",
  "says": { "weighed": ["grams"], "trace": [] },
  "start": "moss",
  "state": {
    "moss": {
      "why": "It is weighed.",
      "take": ["weigh", "--grams"],
      "move": [
        { "completed": "kelp", "when": { "eq": ["heavy", true] }, "say": "weighed" },
        { "completed": "fern" },
        { "failed": "alder" }
      ]
    },
    "kelp": { "why": "Kept.", "rests": "finished" },
    "fern": {
      "why": "Handed back, to be sent again.",
      "rests": "returned",
      "move": [{ "go": "moss", "when": { "not": { "field": "light" } } }]
    },
    "alder": { "why": "The scale broke.", "rests": "failed", "odd": [null, false, -3, 4, 0.5] }
  }
}"#;

/// The same weave with no `why` and no `rests` anywhere.
const UNSAID: &str = r#"{
  "weavecode": 0.1,
  "start": "moss",
  "state": {
    "moss": { "take": "weigh", "move": [{ "completed": "kelp" }, { "failed": "alder" }] },
    "kelp": {},
    "alder": {}
  }
}"#;

fn reading(weave: &str) -> Reading {
    read(weave.as_bytes()).expect("a reading")
}

/// What a reading holds of one state: its name, its `why`, its kind of rest,
/// whether it has a way out, and whether it is a resting state.
type Row<'a> = (&'a str, Option<&'a str>, Option<Rest>, bool, bool);

/// What a reading holds of each state, in its order.
fn rows(reading: &Reading) -> Vec<Row<'_>> {
    reading
        .states()
        .iter()
        .map(|state| {
            (
                state.name(),
                state.why(),
                state.rest(),
                state.has_way_out(),
                state.is_resting(),
            )
        })
        .collect()
}

/// A weave whose one state, also its start, has this body.
fn one_state(body: &str) -> String {
    format!(r#"{{"start":"moss","state":{{"moss":{body}}}}}"#)
}

/// A weave with this many written states, the first its start.
fn with_states(count: usize) -> String {
    let states: Vec<String> = (0..count).map(|at| format!(r#""s{at}":{{}}"#)).collect();
    format!(r#"{{"start":"s0","state":{{{}}}}}"#, states.join(","))
}

/// A weave as large as this many bytes, padded after its last brace.
fn padded(bytes: usize) -> Vec<u8> {
    let mut weave = one_state("{}").into_bytes();
    weave.resize(bytes, b' ');
    weave
}

/// `WEAVE-read`: the reading hands the weave's words on as written, whole,
/// so the document itself travels with the parse of it and a character can
/// be given what the weave actually wrote.
#[test]
fn a_reading_hands_the_weaves_words_on_as_written() {
    let reading = reading(SAID);

    assert_eq!(reading.words(), SAID.as_bytes());
}

/// `WEAVE-read`: the weave's `why`, its start, and each state in the order
/// written, with its `why`, its kind of rest, and whether it has a way out.
#[test]
fn a_weave_that_says_why_and_rests_reads_with_each_state_in_the_order_written() {
    let weave = SAID;

    let reading = reading(weave);

    assert_eq!(
        (reading.why(), reading.start(), rows(&reading)),
        (
            Some("A thing is weighed, then kept or handed back."),
            "moss",
            vec![
                ("moss", Some("It is weighed."), None, true, false),
                ("kelp", Some("Kept."), Some(Rest::Finished), false, true),
                (
                    "fern",
                    Some("Handed back, to be sent again."),
                    Some(Rest::Returned),
                    true,
                    true
                ),
                (
                    "alder",
                    Some("The scale broke."),
                    Some(Rest::Failed),
                    false,
                    true
                ),
            ]
        )
    );
}

/// `WEAVE-read`: a weave that says no `why` and no `rests` reads with none.
#[test]
fn a_weave_that_says_no_why_and_no_rests_reads_with_none() {
    let weave = UNSAID;

    let reading = reading(weave);

    assert_eq!(
        (reading.why(), reading.start(), rows(&reading)),
        (
            None,
            "moss",
            vec![
                ("moss", None, None, true, false),
                ("kelp", None, None, false, true),
                ("alder", None, None, false, true),
            ]
        )
    );
}

/// `WEAVE-read-rest`: each of the four words reads as its kind, and the kind
/// gives the word back.
#[rstest]
#[case("finished", Rest::Finished)]
#[case("failed", Rest::Failed)]
#[case("returned", Rest::Returned)]
#[case("forwarded", Rest::Forwarded)]
fn each_word_of_rests_reads_as_its_kind(#[case] word: &str, #[case] rest: Rest) {
    let weave = one_state(&format!(r#"{{"rests":"{word}"}}"#));

    let reading = reading(&weave);

    assert_eq!(
        reading
            .state("moss")
            .map(|state| (state.rest(), rest.word())),
        Some((Some(rest), word))
    );
}

/// `WEAVE-read-rest`: a state with no `rests` and no way out is a resting
/// state with no kind.
#[test]
fn a_state_with_no_rests_and_no_way_out_is_a_resting_state_with_no_kind() {
    let weave = one_state("{}");

    let reading = reading(&weave);

    assert_eq!(
        reading
            .state("moss")
            .map(|state| (state.rest(), state.has_way_out(), state.is_resting())),
        Some((None, false, true))
    );
}

/// `WEAVE-read-rest`: a state rests when it says `rests`, or when it says
/// none and has no way out; a way out that says nowhere to go is none.
#[rstest]
#[case::rests_and_a_way_out(r#"{"rests":"returned","move":[{"go":"moss"}]}"#, true, true)]
#[case::a_way_out_alone(r#"{"move":[{"go":"moss"}]}"#, true, false)]
#[case::an_otherwise(r#"{"move":[{"otherwise":"moss"}]}"#, true, false)]
#[case::no_ways(r#"{"move":[]}"#, false, true)]
#[case::ways_that_go_nowhere(r#"{"move":[7,{},{"go":7}]}"#, false, true)]
#[case::a_move_that_is_no_list(r#"{"move":"moss"}"#, false, true)]
fn a_state_rests_when_it_says_so_or_has_no_way_out(
    #[case] body: &str,
    #[case] way_out: bool,
    #[case] resting: bool,
) {
    let weave = one_state(body);

    let reading = reading(&weave);

    assert_eq!(
        reading
            .state("moss")
            .map(|state| (state.has_way_out(), state.is_resting())),
        Some((way_out, resting))
    );
}

/// `WEAVE-read`: a state a way out goes to that is not written under `state`
/// is a state, after the written ones, with no `why`, no kind of rest, and no
/// way out.
#[rstest]
#[case("go")]
#[case("otherwise")]
#[case("completed")]
#[case("failed")]
fn a_state_only_a_way_out_names_comes_after_the_written_ones(#[case] goes: &str) {
    let weave = format!(
        r#"{{"start":"moss","state":{{"moss":{{"move":[{{"{goes}":"reed"}},{{"{goes}":"kelp"}},{{"{goes}":"reed"}}]}},"kelp":{{}}}}}}"#
    );

    let reading = reading(&weave);

    assert_eq!(
        rows(&reading),
        vec![
            ("moss", None, None, true, false),
            ("kelp", None, None, false, true),
            ("reed", None, None, false, true),
        ]
    );
}

/// `WEAVE-read`: the start may be a state only a way out names.
#[test]
fn a_start_only_a_way_out_names_is_a_start_the_weave_has() {
    let weave = r#"{"start":"reed","state":{"moss":{"move":[{"go":"reed"}]}}}"#;

    let reading = reading(weave);

    assert_eq!(reading.start(), "reed");
}

/// `WEAVE-read`: a name written twice keeps its first place and its last
/// body, and a key written twice says what it said last.
#[test]
fn a_name_written_twice_keeps_its_first_place_and_its_last_body() {
    let weave = r#"{"start":"kelp","start":"moss","state":{"moss":{"why":"First."},"kelp":{},"moss":{"why":"Last."}}}"#;

    let reading = reading(weave);

    assert_eq!(
        (reading.start(), rows(&reading)),
        (
            "moss",
            vec![
                ("moss", Some("Last."), None, false, true),
                ("kelp", None, None, false, true),
            ]
        )
    );
}

/// `WEAVE-read`: a reading answers nothing for a name the weave does not
/// have.
#[test]
fn a_reading_has_no_state_of_a_name_the_weave_does_not_have() {
    let weave = one_state("{}");

    let reading = reading(&weave);

    assert_eq!(reading.state("reed"), None);
}

/// `WEAVE-read-refuse`: a name, a `why`, a weave, and a count of states at
/// their largest read.
#[rstest]
#[case::a_name(format!(r#"{{"start":"moss","state":{{"moss":{{}},"{}":{{}}}}}}"#, "n".repeat(STATE_NAME_BYTES)), 2)]
#[case::a_name_a_way_out_goes_to(one_state(&format!(r#"{{"move":[{{"go":"{}"}}]}}"#, "n".repeat(STATE_NAME_BYTES))), 2)]
#[case::a_why(one_state(&format!(r#"{{"why":"{}"}}"#, "w".repeat(WHY_BYTES))), 1)]
#[case::states(with_states(STATES), STATES)]
fn a_weave_at_its_largest_reads(#[case] weave: String, #[case] states: usize) {
    let weave = weave.into_bytes();

    let read = read(&weave);

    assert_eq!(read.map(|reading| reading.states().len()), Ok(states));
}

/// `WEAVE-read-refuse`: a weave of exactly 2,097,152 bytes reads.
#[test]
fn a_weave_of_the_largest_size_reads() {
    let weave = padded(WEAVE_BYTES);

    let read = read(&weave);

    assert_eq!(read.map(|reading| reading.states().len()), Ok(1));
}

/// `WEAVE-read-refuse`: a weave over 2,097,152 bytes is refused, and the
/// refusal names the weave.
#[test]
fn a_weave_one_byte_over_the_largest_size_is_refused() {
    let weave = padded(WEAVE_BYTES + 1);

    let refused = read(&weave).expect_err("a refusal");

    assert_eq!(
        (refused.clone(), refused.to_string()),
        (
            Refused::TooLarge { bytes: 2_097_153 },
            "the weave: 2097153 bytes is over the largest weave, 2097152 bytes".to_owned()
        )
    );
}

/// `WEAVE-read-refuse`: each refusal, with the words that name its place.
#[rstest]
#[case::not_json(
    "moss".to_owned(),
    Refused::NotAnObject { place: Place::Weave },
    "the weave: not a JSON object"
)]
#[case::json_but_no_object(
    r#"["moss"]"#.to_owned(),
    Refused::NotAnObject { place: Place::Weave },
    "the weave: not a JSON object"
)]
#[case::states_that_are_no_object(
    r#"{"start":"moss","state":["moss"]}"#.to_owned(),
    Refused::NotAnObject { place: Place::States },
    "`state`: not a JSON object"
)]
#[case::a_state_that_is_no_object(
    one_state("7"),
    Refused::NotAnObject { place: Place::State("moss".to_owned()) },
    "state \"moss\": not a JSON object"
)]
#[case::no_start(
    r#"{"state":{"moss":{}}}"#.to_owned(),
    Refused::NoStart,
    "`start`: the weave names no start"
)]
#[case::a_start_that_is_no_text(
    r#"{"start":7,"state":{"moss":{}}}"#.to_owned(),
    Refused::NoStart,
    "`start`: the weave names no start"
)]
#[case::an_empty_start(
    r#"{"start":"","state":{"moss":{}}}"#.to_owned(),
    Refused::NoStart,
    "`start`: the weave names no start"
)]
#[case::a_start_the_weave_does_not_have(
    r#"{"start":"reed","state":{"moss":{}}}"#.to_owned(),
    Refused::UnknownStart,
    "`start`: the weave names a start it does not have"
)]
#[case::a_start_and_no_states(
    r#"{"start":"reed"}"#.to_owned(),
    Refused::UnknownStart,
    "`start`: the weave names a start it does not have"
)]
#[case::more_than_a_thousand_states(
    with_states(STATES + 1),
    Refused::TooManyStates,
    "`state`: the weave has more than 1000 states"
)]
#[case::a_thousand_states_and_one_a_way_out_names(
    with_states(STATES).replacen("{}", r#"{"move":[{"go":"reed"}]}"#, 1),
    Refused::TooManyStates,
    "`state`: the weave has more than 1000 states"
)]
#[case::an_empty_name(
    r#"{"start":"moss","state":{"moss":{},"":{}}}"#.to_owned(),
    Refused::Name { place: Place::StateAt(1), fault: NameFault::Empty },
    "state number 1, counted from zero: the state's name is empty"
)]
#[case::a_name_too_long(
    format!(r#"{{"start":"moss","state":{{"{}":{{}}}}}}"#, "n".repeat(STATE_NAME_BYTES + 1)),
    Refused::Name { place: Place::StateAt(0), fault: NameFault::TooLong },
    "state number 0, counted from zero: the state's name is over 200 bytes"
)]
#[case::a_way_out_to_an_empty_name(
    one_state(r#"{"move":[{"go":""}]}"#),
    Refused::Name { place: Place::WayOut("moss".to_owned()), fault: NameFault::Empty },
    "a way out of state \"moss\": the state's name is empty"
)]
#[case::a_way_out_to_a_name_too_long(
    one_state(&format!(r#"{{"move":[{{"go":"{}"}}]}}"#, "n".repeat(STATE_NAME_BYTES + 1))),
    Refused::Name { place: Place::WayOut("moss".to_owned()), fault: NameFault::TooLong },
    "a way out of state \"moss\": the state's name is over 200 bytes"
)]
#[case::an_empty_why_of_the_weave(
    r#"{"why":"","start":"moss","state":{"moss":{}}}"#.to_owned(),
    Refused::Why { place: Place::Weave, fault: WhyFault::Empty },
    "the weave: `why` is empty; it is 1 to 500 bytes of text"
)]
#[case::a_why_too_long(
    one_state(&format!(r#"{{"why":"{}"}}"#, "w".repeat(WHY_BYTES + 1))),
    Refused::Why { place: Place::State("moss".to_owned()), fault: WhyFault::TooLong },
    "state \"moss\": `why` is too long; it is 1 to 500 bytes of text"
)]
#[case::a_why_with_a_control_character(
    one_state(r#"{"why":"a bell \u0007 rings"}"#),
    Refused::Why { place: Place::State("moss".to_owned()), fault: WhyFault::Control },
    "state \"moss\": `why` holds a control character; it is 1 to 500 bytes of text"
)]
#[case::a_why_that_is_no_text(
    one_state(r#"{"why":["It is weighed."]}"#),
    Refused::Why { place: Place::State("moss".to_owned()), fault: WhyFault::NotText },
    "state \"moss\": `why` is not a text; it is 1 to 500 bytes of text"
)]
#[case::a_rests_that_is_a_fifth_word(
    one_state(r#"{"rests":"paused"}"#),
    Refused::Rests { state: "moss".to_owned() },
    "state \"moss\": `rests` is not one of finished, failed, returned, forwarded"
)]
#[case::a_rests_that_is_no_text(
    one_state(r#"{"rests":true}"#),
    Refused::Rests { state: "moss".to_owned() },
    "state \"moss\": `rests` is not one of finished, failed, returned, forwarded"
)]
fn a_weave_with_a_fault_is_refused_in_words_that_name_the_place(
    #[case] weave: String,
    #[case] refusal: Refused,
    #[case] words: &str,
) {
    let weave = weave.into_bytes();

    let refused = read(&weave).expect_err("a refusal");

    assert_eq!(
        (refused.clone(), refused.to_string()),
        (refusal, words.to_owned())
    );
}

/// `WEAVE-read-refuse`: bytes that are not UTF-8 are refused as no JSON
/// object.
#[test]
fn bytes_that_are_not_text_are_refused() {
    let weave = [b'{', 0xff, b'}'];

    let read = read(&weave);

    assert_eq!(
        read,
        Err(Refused::NotAnObject {
            place: Place::Weave
        })
    );
}

/// A word weavecode or these tests write: a key, a kind of rest, a made-up
/// name, or nothing.
fn word() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "start",
        "state",
        "why",
        "rests",
        "move",
        "go",
        "otherwise",
        "completed",
        "failed",
        "finished",
        "returned",
        "forwarded",
        "moss",
        "kelp",
        "",
    ])
    .prop_map(str::to_owned)
}

/// Any JSON, leaning to the keys and words reading looks at.
fn json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<f64>().prop_map(Value::from),
        any::<String>().prop_map(Value::from),
        word().prop_map(Value::from),
    ];
    leaf.prop_recursive(5, 96, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::Array),
            prop::collection::vec((word(), inner), 0..6)
                .prop_map(|entries| Value::Object(entries.into_iter().collect())),
        ]
    })
}

proptest! {
    /// `WEAVE-property`: for arbitrary bytes, reading answers a reading or a
    /// refusal, never panics, and answers the same for the same bytes.
    #[test]
    fn arbitrary_bytes_read_the_same_twice_and_never_panic(
        weave in prop::collection::vec(any::<u8>(), 0..4_096),
    ) {
        let first = read(&weave);

        let second = read(&weave);

        prop_assert_eq!(first, second);
    }

    /// `WEAVE-property`: for arbitrary JSON, reading answers a reading or a
    /// refusal, never panics, and answers the same for the same bytes; a
    /// reading has its start among its states.
    #[test]
    fn arbitrary_json_reads_the_same_twice_and_never_panics(weave in json()) {
        let weave = serde_json::to_vec(&weave).expect("JSON as bytes");

        let first = read(&weave);
        let second = read(&weave);

        prop_assert!(first.as_ref().map_or(true, |reading| reading.state(reading.start()).is_some()));
        prop_assert_eq!(first, second);
    }
}
