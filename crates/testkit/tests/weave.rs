// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The weave port's fake (`specs/11-weaves.md`, `WEAVE-fake`): it holds
//! records in memory, follows a weave given as data, logs every call, and
//! has one trouble for each reason of `WEAVE-error`.

use std::time::{Duration, UNIX_EPOCH};

use rstest::rstest;
use serde_json::{Value, json};
use thread_flow_ports::weave::{
    BODY_BYTES, Fields, HEALTH_TEXT_BYTES, Health, ID_BYTES, Post, RECORDS_MOST, Reason, Record,
    Running, STATE_BYTES, Weave, WeaveError,
};
use thread_flow_testkit::weave::{Asked, Call, FakeWeave};

/// A weave of three states, as data.
const WRITTEN: &[u8] =
    br#"{"weavecode":0.1,"start":"alpha","state":{"alpha":{},"beta":{},"gamma":{}}}"#;

fn at() -> Running {
    // Nothing listens here: 192.0.2.0/24 is kept for documents (RFC 5737).
    Running::at("http://192.0.2.1:9", Some("WEAVE_TOKEN"))
}

fn fields(value: Value) -> Fields {
    value.as_object().expect("an object").clone()
}

fn words(text: &str) -> Fields {
    fields(json!({ "words": text }))
}

fn fake() -> FakeWeave {
    FakeWeave::following(WRITTEN)
}

/// A fake that holds one record, under the id `1`, at the start.
fn holding_one() -> FakeWeave {
    let fake = fake();
    fake.post(&at(), &Post::to_start(words("hello"), "k1"))
        .expect("a post");
    fake
}

fn reason<T>(result: Result<T, WeaveError>) -> Option<Reason> {
    result.err().map(|error| error.reason())
}

/// `WEAVE-fake`: a posted record is held in memory, at the weave's start,
/// from the fake's time, and a get answers it.
#[test]
fn weave_fake_holds_a_posted_record_at_the_weaves_start() {
    let fake = fake();
    fake.set_now(UNIX_EPOCH + Duration::from_secs(5));

    let id = fake
        .post(&at(), &Post::to_start(words("hello"), "k1"))
        .expect("a post");

    assert_eq!(
        (fake.record(&at(), &id), fake.held().len()),
        (
            Ok(Record {
                id: String::from("1"),
                state: String::from("alpha"),
                since: UNIX_EPOCH + Duration::from_secs(5),
                fields: words("hello"),
            }),
            1
        )
    );
}

/// `WEAVE-fake`: the fake answers at an address nothing listens on, so it
/// opens no socket.
#[test]
fn weave_fake_answers_at_an_address_nothing_listens_on() {
    let fake = fake();

    let health = fake.health(&at());

    assert_eq!(
        health,
        Ok(Health {
            build: String::from("fake"),
            weavecode: String::from("0.1"),
            name: String::from("fake"),
            sha256: "0".repeat(64),
        })
    );
}

/// `WEAVE-fake`: the fake serves the weave it was given, byte for byte.
#[test]
fn weave_fake_serves_the_weave_it_follows_as_written() {
    assert_eq!(fake().weave(&at()), Ok(WRITTEN.to_vec()));
}

/// `WEAVE-fake`: a post that names a state of the weave is placed there.
#[test]
fn weave_fake_follows_the_weave_to_a_named_state() {
    let fake = fake();

    let id = fake
        .post(&at(), &Post::to_state(words("hello"), "k1", "beta"))
        .expect("a post");

    assert_eq!(
        fake.record(&at(), &id).map(|record| record.state),
        Ok(String::from("beta"))
    );
}

/// `WEAVE-fake`, `WEAVE-error`: a state the weave does not have is
/// `NoSuchState`, for a post and for the records of a state, and nothing is
/// held.
#[test]
fn weave_fake_refuses_a_state_the_weave_does_not_have() {
    let fake = fake();

    let refused = (
        reason(fake.post(&at(), &Post::to_state(words("hello"), "k1", "nowhere"))),
        reason(fake.records(&at(), "nowhere")),
    );

    assert_eq!(
        (refused, fake.held()),
        (
            (Some(Reason::NoSuchState), Some(Reason::NoSuchState)),
            Vec::new()
        )
    );
}

/// `WEAVE-fake`: bytes that are no weave are still served as they are, and
/// a post to the start they do not name is refused.
#[test]
fn weave_fake_serves_bytes_that_are_no_weave_and_holds_nothing_for_them() {
    let fake = FakeWeave::following(b"not a weave");

    let answers = (
        fake.weave(&at()),
        reason(fake.post(&at(), &Post::to_start(words("hello"), "k1"))),
    );

    assert_eq!(
        answers,
        (Ok(b"not a weave".to_vec()), Some(Reason::Refused))
    );
}

/// `WEAVE-fake`: every call is logged, in order, with what it was handed and
/// the running weave it named.
#[test]
fn weave_fake_logs_every_call_it_gets() {
    let fake = fake();
    let post = Post::to_start(words("hello"), "k1");
    let patch = words("again");

    let answered = [
        fake.health(&at()).is_ok(),
        fake.weave(&at()).is_ok(),
        fake.post(&at(), &post).is_ok(),
        fake.record(&at(), "1").is_ok(),
        fake.patch(&at(), "1", &patch).is_ok(),
        fake.records(&at(), "alpha").is_ok(),
    ];

    assert_eq!(
        (answered, fake.calls(), fake.log().first().cloned()),
        (
            [true; 6],
            vec![
                Call::Health,
                Call::Weave,
                Call::Post(post),
                Call::Record(String::from("1")),
                Call::Patch {
                    id: String::from("1"),
                    patch
                },
                Call::Records(String::from("alpha")),
            ],
            Some(Asked {
                at: at(),
                call: Call::Health
            })
        )
    );
}

/// `WEAVE-fake`: a call that fails is logged too.
#[test]
fn weave_fake_logs_a_call_that_fails() {
    let fake = fake();

    let got = reason(fake.record(&at(), "7"));

    assert_eq!(
        (got, fake.calls()),
        (Some(Reason::NotHeld), vec![Call::Record(String::from("7"))])
    );
}

/// `WEAVE-fake`, `WEAVE-error`: there is one trouble for each reason, and a
/// call in trouble fails with exactly that reason.
#[rstest]
#[case::no_token(Reason::NoToken)]
#[case::unreachable(Reason::Unreachable)]
#[case::timed_out(Reason::TimedOut)]
#[case::unauthorized(Reason::Unauthorized)]
#[case::not_held(Reason::NotHeld)]
#[case::no_such_state(Reason::NoSuchState)]
#[case::busy(Reason::Busy)]
#[case::refused(Reason::Refused)]
#[case::too_large(Reason::TooLarge)]
#[case::unreadable(Reason::Unreadable)]
fn weave_fake_has_one_trouble_for_each_reason(#[case] trouble: Reason) {
    let fake = holding_one();
    fake.trouble(trouble);

    let got = reason(fake.record(&at(), "1"));

    assert_eq!(got, Some(trouble));
}

/// `WEAVE-fake`: a health call sends no token, so the two troubles of a
/// token leave it answering; every other trouble fails it.
#[rstest]
#[case::no_token(Reason::NoToken, None)]
#[case::unauthorized(Reason::Unauthorized, None)]
#[case::unreachable(Reason::Unreachable, Some(Reason::Unreachable))]
fn weave_fake_a_token_trouble_leaves_health_answering(
    #[case] trouble: Reason,
    #[case] want: Option<Reason>,
) {
    let fake = fake();
    fake.trouble(trouble);

    let got = reason(fake.health(&at()));

    assert_eq!(got, want);
}

/// `WEAVE-fake`: a trouble lasts until it is ended, and changes no record.
#[test]
fn weave_fake_a_trouble_ends_when_the_fake_is_calmed() {
    let fake = holding_one();
    fake.trouble(Reason::Unreachable);
    let troubled = reason(fake.record(&at(), "1"));

    fake.calm();

    assert_eq!(
        (
            troubled,
            fake.record(&at(), "1").map(|record| record.fields)
        ),
        (Some(Reason::Unreachable), Ok(words("hello")))
    );
}

/// `WEAVE-key`: a post repeated with the same key answers the same record id
/// and makes no second record.
#[test]
fn weave_key_the_fake_answers_a_repeated_key_with_the_same_id() {
    let fake = fake();
    let post = Post::to_start(words("hello"), "k1");

    let ids = (fake.post(&at(), &post), fake.post(&at(), &post));

    assert_eq!(
        (ids, fake.held().len()),
        ((Ok(String::from("1")), Ok(String::from("1"))), 1)
    );
}

/// `WEAVE-fake`: a test moves a record as a way out would, and the record
/// enters the state at the fake's time.
#[test]
fn weave_fake_a_test_moves_a_record_to_a_state_of_the_weave() {
    let fake = holding_one();
    fake.pass(Duration::from_secs(9));

    fake.move_to("1", "gamma");

    assert_eq!(
        fake.record(&at(), "1")
            .map(|record| (record.state, record.since)),
        Ok((String::from("gamma"), UNIX_EPOCH + Duration::from_secs(9)))
    );
}

/// `WEAVE-fake`: a move to a state the weave does not have is a wrong test.
#[test]
#[should_panic(expected = "no state")]
fn weave_fake_a_move_to_a_state_the_weave_does_not_have_fails_the_test() {
    holding_one().move_to("1", "nowhere");
}

/// `WEAVE-fake`: a move of a record that is not held is a wrong test.
#[test]
#[should_panic(expected = "a record held under the id")]
fn weave_fake_a_move_of_a_record_not_held_fails_the_test() {
    fake().move_to("7", "beta");
}

/// `WEAVE-fake`, `WEAVE-error`: a patch of a record whose state's command
/// is running is `Busy` and changes nothing, until the command ends.
#[test]
fn weave_fake_a_patch_is_busy_while_the_states_command_runs() {
    let fake = holding_one();
    fake.set_busy("1", true);
    let busy = reason(fake.patch(&at(), "1", &words("again")));
    let unchanged = fake.held();

    fake.set_busy("1", false);

    assert_eq!(
        (
            busy,
            unchanged.first().map(|record| record.fields.clone()),
            fake.patch(&at(), "1", &words("again"))
                .map(|record| record.fields)
        ),
        (Some(Reason::Busy), Some(words("hello")), Ok(words("again")))
    );
}

/// `WEAVE-fake`, `WEAVE-error`: a record the weave let go of is `NotHeld`,
/// for a get and for a patch.
#[test]
fn weave_fake_a_record_let_go_is_not_held() {
    let fake = holding_one();

    fake.let_go("1");

    assert_eq!(
        (
            reason(fake.record(&at(), "1")),
            reason(fake.patch(&at(), "1", &words("again")))
        ),
        (Some(Reason::NotHeld), Some(Reason::NotHeld))
    );
}

/// `WEAVE-calls`: a patch is laid over the record as a JSON Merge Patch: a
/// field given is set, `null` removes one, and an object is laid field by
/// field.
#[rstest]
#[case::sets(json!({ "answer": "yes" }), json!({ "words": "hello", "in": { "a": 1, "b": 2 }, "answer": "yes" }))]
#[case::replaces(json!({ "words": "bye" }), json!({ "words": "bye", "in": { "a": 1, "b": 2 } }))]
#[case::removes(json!({ "words": null }), json!({ "in": { "a": 1, "b": 2 } }))]
#[case::lays_an_object(json!({ "in": { "a": null, "c": 3 } }), json!({ "words": "hello", "in": { "b": 2, "c": 3 } }))]
#[case::a_new_object(json!({ "new": { "x": 1, "y": null } }), json!({ "words": "hello", "in": { "a": 1, "b": 2 }, "new": { "x": 1 } }))]
#[case::an_object_over_a_text(json!({ "words": { "x": 1 } }), json!({ "words": { "x": 1 }, "in": { "a": 1, "b": 2 } }))]
fn weave_calls_the_fake_lays_a_patch_as_a_merge_patch(#[case] patch: Value, #[case] want: Value) {
    let fake = fake();
    let record = fields(json!({ "words": "hello", "in": { "a": 1, "b": 2 } }));
    fake.post(&at(), &Post::to_start(record, "k1"))
        .expect("a post");

    let patched = fake.patch(&at(), "1", &fields(patch));

    assert_eq!(patched.map(|record| record.fields), Ok(fields(want)));
}

/// `WEAVE-calls`: the records of one state are the ones held in it, in the
/// order each was first held.
#[test]
fn weave_calls_the_fake_answers_the_records_of_one_state_in_order() {
    let fake = fake();
    let posts = [
        Post::to_state(words("one"), "k1", "beta"),
        Post::to_start(words("two"), "k2"),
        Post::to_state(words("three"), "k3", "beta"),
    ];
    let ids = posts.map(|post| fake.post(&at(), &post).expect("a post"));

    let held = fake.records(&at(), "beta");

    assert_eq!(
        (
            ids,
            held.map(|records| records
                .into_iter()
                .map(|record| record.fields)
                .collect::<Vec<_>>())
        ),
        (
            [String::from("1"), String::from("2"), String::from("3")],
            Ok(vec![words("one"), words("three")])
        )
    );
}

/// `WEAVE-fake`: the health answer is data a test sets.
#[test]
fn weave_fake_says_the_health_a_test_gives_it() {
    let fake = fake();
    let health = Health {
        build: String::from("0.1.0+abc"),
        weavecode: String::from("0.1"),
        name: String::from("loop"),
        sha256: "a".repeat(64),
    };

    fake.says(health.clone());

    assert_eq!(fake.health(&at()), Ok(health));
}

/// `WEAVE-bounds`: a message over its largest size fails as `TooLarge` in
/// either direction, with nothing sent or nothing kept.
#[rstest]
#[case::a_record_id(|fake: &FakeWeave| reason(fake.record(&at(), &"i".repeat(ID_BYTES + 1))))]
#[case::a_patched_id(|fake: &FakeWeave| reason(fake.patch(&at(), &"i".repeat(ID_BYTES + 1), &Fields::new())))]
#[case::a_patch(|fake: &FakeWeave| reason(fake.patch(&at(), "1", &words(&"x".repeat(BODY_BYTES)))))]
#[case::a_record_after_its_patch(|fake: &FakeWeave| {
    let half = "x".repeat(BODY_BYTES / 2);
    fake.patch(&at(), "1", &fields(json!({ "a": half }))).expect("a patch that fits");
    reason(fake.patch(&at(), "1", &fields(json!({ "b": half }))))
})]
#[case::a_posted_record(|fake: &FakeWeave| reason(fake.post(&at(), &Post::to_start(words(&"x".repeat(BODY_BYTES)), "k2"))))]
#[case::a_states_name(|fake: &FakeWeave| reason(fake.records(&at(), &"s".repeat(STATE_BYTES + 1))))]
#[case::a_health_text(|fake: &FakeWeave| {
    fake.says(Health { build: "b".repeat(HEALTH_TEXT_BYTES + 1), weavecode: String::new(), name: String::new(), sha256: String::new() });
    reason(fake.health(&at()))
})]
fn weave_bounds_the_fake_fails_a_message_over_its_size_as_too_large(
    #[case] call: fn(&FakeWeave) -> Option<Reason>,
) {
    let fake = holding_one();

    let got = call(&fake);

    assert_eq!(
        (
            got,
            fake.held().len(),
            fake.held()
                .iter()
                .all(|record| !record.fields.contains_key("b"))
        ),
        (Some(Reason::TooLarge), 1, true)
    );
}

/// `WEAVE-bounds`: a weave as written over 2 MiB fails as `TooLarge`.
#[test]
fn weave_bounds_the_fake_fails_a_weave_over_its_size_as_too_large() {
    let fake = FakeWeave::following(&vec![b' '; BODY_BYTES + 1]);

    assert_eq!(reason(fake.weave(&at())), Some(Reason::TooLarge));
}

/// `WEAVE-bounds`: more than 1,000 records of one state fail as `TooLarge`.
#[test]
fn weave_bounds_the_fake_fails_more_than_a_thousand_records_as_too_large() {
    let fake = fake();
    (0..=RECORDS_MOST)
        .map(|n| Post::to_start(Fields::new(), &format!("k{n}")))
        .for_each(|post| drop(fake.post(&at(), &post)));

    let got = reason(fake.records(&at(), "alpha"));

    assert_eq!((got, fake.held().len()), (Some(Reason::TooLarge), 1_001));
}
