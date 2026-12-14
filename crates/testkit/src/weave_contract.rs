// SPDX-License-Identifier: LicenseRef-Proprietary
//! The one contract suite of the weave port (`specs/11-weaves.md`,
//! `WEAVE-contract`): written once, and run over the fake and over every
//! adapter. It covers `WEAVE-calls`, `WEAVE-bounds`, `WEAVE-timeout`,
//! `WEAVE-error`, and `WEAVE-key`.
//!
//! Each check is one public function over a [`Bench`], the implementation
//! under test with a running weave that follows [`WRITTEN`] and holds no
//! record yet. [`weave_contract!`](crate::weave_contract!) makes one test
//! of each check, so an implementation's test file is one line.

use serde_json::{Value, json};
use thread_flow_ports::weave::{
    BODY_BYTES, ERROR_BYTES, Fields, ID_BYTES, KEY_BYTES, Post, RECORDS_MOST, Reason, Record,
    Running, SHA256_BYTES, STATE_BYTES, Weave, WeaveError,
};

use crate::weave::FakeWeave;

/// The weave every bench's running weave follows: it starts at `alpha`, and
/// has the states `alpha` and `beta`.
pub const WRITTEN: &[u8] = br#"{"weavecode":0.1,"start":"alpha","state":{"alpha":{},"beta":{}}}"#;

/// An implementation of the port set up for the suite: the port, the
/// running weave it reaches, and a way to put that weave in trouble.
pub trait Bench {
    /// The port under test.
    fn port(&self) -> &dyn Weave;

    /// The running weave a call names now. It follows [`WRITTEN`]. The suite
    /// asks again before each call, since a trouble may change the answer.
    fn at(&self) -> Running;

    /// Arranges that calls from now on fail with `reason`, in the way this
    /// implementation meets that reason.
    fn trouble(&self, reason: Reason);

    /// Ends the trouble.
    fn calm(&self);
}

impl Bench for FakeWeave {
    fn port(&self) -> &dyn Weave {
        self
    }

    fn at(&self) -> Running {
        Running::at("http://weave.invalid", None)
    }

    fn trouble(&self, reason: Reason) {
        FakeWeave::trouble(self, reason);
    }

    fn calm(&self) {
        FakeWeave::calm(self);
    }
}

/// The JSON object `value` as a record's fields.
///
/// # Panics
///
/// When `value` is not a JSON object: a test that hands another is wrong.
#[must_use]
pub fn fields(value: Value) -> Fields {
    value.as_object().expect("an object").clone()
}

/// A record's fields that hold `text` as its words.
#[must_use]
pub fn words(text: &str) -> Fields {
    fields(json!({ "words": text }))
}

/// The reason `result` failed with, or none when it answered.
pub fn reason<T>(result: Result<T, WeaveError>) -> Option<Reason> {
    result.err().map(|error| error.reason())
}

/// Posts `record` to the start under `key`, and answers its id.
fn posted(bench: &dyn Bench, record: Fields, key: &str) -> String {
    bench
        .port()
        .post(&bench.at(), &Post::to_start(record, key))
        .expect("a post")
}

/// The fields of the records of `state`, in the order answered.
fn fields_in(bench: &dyn Bench, state: &str) -> Result<Vec<Fields>, WeaveError> {
    let records = bench.port().records(&bench.at(), state)?;
    Ok(records.into_iter().map(|record| record.fields).collect())
}

/// `WEAVE-calls`: health answers that the weave runs, with texts within
/// their sizes and a SHA-256 in hex.
pub fn weave_calls_health_says_what_runs(bench: &dyn Bench) {
    let health = bench.port().health(&bench.at()).expect("a health answer");

    assert_eq!((health.fits(), health.sha256.len()), (Ok(()), SHA256_BYTES));
}

/// `WEAVE-calls`: health sends no token, so it answers when the token is
/// missing.
pub fn weave_calls_health_needs_no_token(bench: &dyn Bench) {
    bench.trouble(Reason::NoToken);

    let health = bench.port().health(&bench.at());

    assert_eq!(reason(health), None);
}

/// `WEAVE-calls`: the weave call answers the weave as written, byte for
/// byte.
pub fn weave_calls_the_weave_is_answered_as_written(bench: &dyn Bench) {
    assert_eq!(bench.port().weave(&bench.at()), Ok(WRITTEN.to_vec()));
}

/// `WEAVE-calls`: a post answers the record id, and a get of it answers the
/// record: its id, its state, and its fields, at the weave's start.
pub fn weave_calls_a_post_is_held_at_the_start_and_a_get_answers_it(bench: &dyn Bench) {
    let id = posted(bench, words("hello"), "k1");

    let record = bench.port().record(&bench.at(), &id).expect("the record");

    assert_eq!(
        (record.id, record.state.as_str(), record.fields),
        (id, "alpha", words("hello"))
    );
}

/// `WEAVE-calls`: a post that names a state is held in that state.
pub fn weave_calls_a_post_to_a_named_state_is_held_there(bench: &dyn Bench) {
    let post = Post::to_state(words("hello"), "k1", "beta");

    let id = bench.port().post(&bench.at(), &post).expect("a post");

    assert_eq!(
        (
            bench
                .port()
                .record(&bench.at(), &id)
                .map(|record| record.state),
            fields_in(bench, "beta"),
            fields_in(bench, "alpha")
        ),
        (
            Ok(String::from("beta")),
            Ok(vec![words("hello")]),
            Ok(Vec::new())
        )
    );
}

/// `WEAVE-calls`: a patch sets a field given and removes one given as
/// `null`, never moves the record, and answers the record as a get then
/// answers it.
pub fn weave_calls_a_patch_answers_the_record_as_it_stands_after(bench: &dyn Bench) {
    let id = posted(
        bench,
        fields(json!({ "words": "hello", "draft": true })),
        "k1",
    );
    let patch = fields(json!({ "answer": "yes", "draft": null }));

    let patched: Result<Record, WeaveError> = bench.port().patch(&bench.at(), &id, &patch);

    assert_eq!(
        (
            patched
                .clone()
                .map(|record| (record.id, record.state, record.fields)),
            bench.port().record(&bench.at(), &id)
        ),
        (
            Ok((
                id,
                String::from("alpha"),
                fields(json!({ "words": "hello", "answer": "yes" }))
            )),
            patched
        )
    );
}

/// `WEAVE-calls`: the records of one state are each record held in it, in
/// the order each was first held, and no record of another state.
pub fn weave_calls_the_records_of_one_state_come_in_the_order_first_held(bench: &dyn Bench) {
    let at = bench.at();
    let posts = [
        Post::to_state(words("one"), "k1", "beta"),
        Post::to_start(words("two"), "k2"),
        Post::to_state(words("three"), "k3", "beta"),
    ];
    let ids = posts.map(|post| bench.port().post(&at, &post).expect("a post"));

    let held = bench.port().records(&at, "beta").expect("the records");

    assert_eq!(
        held.into_iter()
            .map(|record| (record.id, record.fields))
            .collect::<Vec<_>>(),
        vec![
            (ids[0].clone(), words("one")),
            (ids[2].clone(), words("three"))
        ]
    );
}

/// `WEAVE-key`: a post repeated with the same key answers the same record
/// id and makes no second record.
pub fn weave_key_a_repeated_key_answers_the_same_id_and_makes_no_second_record(bench: &dyn Bench) {
    let first = posted(bench, words("hello"), "k1");

    let again = posted(bench, words("hello"), "k1");

    assert_eq!(
        (again, fields_in(bench, "alpha")),
        (first, Ok(vec![words("hello")]))
    );
}

/// `WEAVE-key`: a post with another key makes another record.
pub fn weave_key_another_key_makes_another_record(bench: &dyn Bench) {
    let first = posted(bench, words("hello"), "k1");

    let second = posted(bench, words("hello"), "k2");

    assert_eq!(
        (
            first != second,
            fields_in(bench, "alpha").map(|held| held.len())
        ),
        (true, Ok(2))
    );
}

/// `WEAVE-error`: a get or a patch of an id the weave does not hold fails as
/// `NotHeld`.
pub fn weave_error_an_id_not_held_is_not_held(bench: &dyn Bench) {
    let at = bench.at();

    let failed = (
        reason(bench.port().record(&at, "none-such")),
        reason(bench.port().patch(&at, "none-such", &words("again"))),
    );

    assert_eq!(failed, (Some(Reason::NotHeld), Some(Reason::NotHeld)));
}

/// `WEAVE-error`: a post to a state the weave does not have, and the records
/// of one, fail as `NoSuchState`, and nothing is held.
pub fn weave_error_a_state_the_weave_does_not_have_is_no_such_state(bench: &dyn Bench) {
    let at = bench.at();
    let post = Post::to_state(words("hello"), "k1", "nowhere");

    let failed = (
        reason(bench.port().post(&at, &post)),
        reason(bench.port().records(&at, "nowhere")),
    );

    assert_eq!(
        (failed, fields_in(bench, "alpha"), fields_in(bench, "beta")),
        (
            (Some(Reason::NoSuchState), Some(Reason::NoSuchState)),
            Ok(Vec::new()),
            Ok(Vec::new())
        )
    );
}

/// A call that fails, for its error.
type Failing = fn(&dyn Bench, &str) -> Option<WeaveError>;

/// A patch of the record under `id`, for its error.
fn a_patch(bench: &dyn Bench, id: &str) -> Option<WeaveError> {
    bench.port().patch(&bench.at(), id, &words("again")).err()
}

/// The records of a state the weave has, for the error.
fn the_records(bench: &dyn Bench, _: &str) -> Option<WeaveError> {
    bench.port().records(&bench.at(), "alpha").err()
}

/// `WEAVE-error`: with the weave in the trouble of `trouble`, `call` fails
/// with exactly that reason, and its text is within its size and holds no
/// control character.
fn in_trouble_a_call_fails_as(bench: &dyn Bench, trouble: Reason, call: Failing) {
    let id = posted(bench, words("hello"), "k1");
    bench.trouble(trouble);

    let error = call(bench, &id).expect("a call in trouble fails");

    assert_eq!(
        (
            error.reason(),
            error.text().len() <= ERROR_BYTES,
            error.text().chars().any(char::is_control)
        ),
        (trouble, true, false)
    );
}

/// `WEAVE-error`: `NoToken`, when the token variable is not set or is empty.
pub fn weave_error_in_trouble_a_call_fails_as_no_token(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::NoToken, a_patch);
}

/// `WEAVE-error`: `Unreachable`, when there is no connection to the address.
pub fn weave_error_in_trouble_a_call_fails_as_unreachable(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::Unreachable, a_patch);
}

/// `WEAVE-error`: `TimedOut`, when no answer comes within the longest wait.
pub fn weave_error_in_trouble_a_call_fails_as_timed_out(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::TimedOut, a_patch);
}

/// `WEAVE-error`: `Unauthorized`, when the running weave refuses the token.
pub fn weave_error_in_trouble_a_call_fails_as_unauthorized(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::Unauthorized, a_patch);
}

/// `WEAVE-error`: `NotHeld`, when the running weave holds no such record.
pub fn weave_error_in_trouble_a_call_fails_as_not_held(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::NotHeld, a_patch);
}

/// `WEAVE-error`: `NoSuchState`, when the weave has no state of that name.
pub fn weave_error_in_trouble_a_call_fails_as_no_such_state(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::NoSuchState, the_records);
}

/// `WEAVE-error`: `Busy`, when a patch arrives while the command of the
/// record's state is running.
pub fn weave_error_in_trouble_a_call_fails_as_busy(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::Busy, a_patch);
}

/// `WEAVE-error`: `Refused`, when the running weave refuses the request for
/// any other reason.
pub fn weave_error_in_trouble_a_call_fails_as_refused(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::Refused, a_patch);
}

/// `WEAVE-error`: `TooLarge`, when a message is over its largest size.
pub fn weave_error_in_trouble_a_call_fails_as_too_large(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::TooLarge, a_patch);
}

/// `WEAVE-error`: `Unreadable`, when the answer is not what the call
/// answers.
pub fn weave_error_in_trouble_a_call_fails_as_unreadable(bench: &dyn Bench) {
    in_trouble_a_call_fails_as(bench, Reason::Unreadable, a_patch);
}

/// `WEAVE-timeout`: a call with no answer in time fails as `TimedOut`, the
/// caller goes on without the answer, and a later call answers.
pub fn weave_timeout_a_call_with_no_answer_fails_and_the_caller_goes_on(bench: &dyn Bench) {
    let id = posted(bench, words("hello"), "k1");
    bench.trouble(Reason::TimedOut);
    let timed_out = reason(bench.port().record(&bench.at(), &id));

    bench.calm();

    assert_eq!(
        (
            timed_out,
            bench
                .port()
                .record(&bench.at(), &id)
                .map(|record| record.fields)
        ),
        (Some(Reason::TimedOut), Ok(words("hello")))
    );
}

/// `WEAVE-bounds`: a post whose record, key, or state's name is over its
/// size fails as `TooLarge`, and nothing is kept.
pub fn weave_bounds_a_post_over_a_size_is_too_large_and_nothing_is_kept(bench: &dyn Bench) {
    let at = bench.at();
    let posts = [
        Post::to_start(words(&"x".repeat(BODY_BYTES)), "k1"),
        Post::to_start(words("hello"), &"k".repeat(KEY_BYTES + 1)),
        Post::to_state(words("hello"), "k3", &"s".repeat(STATE_BYTES + 1)),
    ];

    let failed = posts.map(|post| reason(bench.port().post(&at, &post)));

    assert_eq!(
        (failed, fields_in(bench, "alpha")),
        ([Some(Reason::TooLarge); 3], Ok(Vec::new()))
    );
}

/// `WEAVE-bounds`: a patch over its size, and a get or a patch of an id
/// over its size, fail as `TooLarge`, and the record stands as it was.
pub fn weave_bounds_a_patch_or_an_id_over_its_size_is_too_large(bench: &dyn Bench) {
    let at = bench.at();
    let id = posted(bench, words("hello"), "k1");
    let long = "i".repeat(ID_BYTES + 1);

    let failed = [
        reason(
            bench
                .port()
                .patch(&at, &id, &words(&"x".repeat(BODY_BYTES))),
        ),
        reason(bench.port().patch(&at, &long, &words("again"))),
        reason(bench.port().record(&at, &long)),
    ];

    assert_eq!(
        (failed, fields_in(bench, "alpha")),
        ([Some(Reason::TooLarge); 3], Ok(vec![words("hello")]))
    );
}

/// `WEAVE-bounds`: the records of a state whose name is over its size fail
/// as `TooLarge`.
pub fn weave_bounds_a_states_name_over_its_size_is_too_large(bench: &dyn Bench) {
    let long = "s".repeat(STATE_BYTES + 1);

    let failed = reason(bench.port().records(&bench.at(), &long));

    assert_eq!(failed, Some(Reason::TooLarge));
}

/// `WEAVE-bounds`: more than 1,000 records of one state fail as `TooLarge`,
/// and 1,000 are answered.
pub fn weave_bounds_the_records_of_one_state_are_at_most_a_thousand(bench: &dyn Bench) {
    let at = bench.at();
    (0..RECORDS_MOST)
        .map(|n| Post::to_start(Fields::new(), &format!("k{n}")))
        .for_each(|post| drop(bench.port().post(&at, &post)));
    let at_most = bench.port().records(&at, "alpha").map(|held| held.len());

    posted(bench, Fields::new(), "one-more");

    assert_eq!(
        (at_most, reason(bench.port().records(&at, "alpha"))),
        (Ok(RECORDS_MOST), Some(Reason::TooLarge))
    );
}

/// `WEAVE-bounds`: an answer that is over 2 MiB as a whole fails as
/// `TooLarge`, though each record in it is within its size.
pub fn weave_bounds_an_answer_over_its_size_is_too_large(bench: &dyn Bench) {
    let third = words(&"x".repeat(BODY_BYTES * 2 / 5));
    let ids = ["k1", "k2", "k3"].map(|key| posted(bench, third.clone(), key));

    let failed = reason(bench.port().records(&bench.at(), "alpha"));

    assert_eq!((ids.len(), failed), (3, Some(Reason::TooLarge)));
}

/// Makes one test of each check of the weave port's contract suite
/// (`WEAVE-contract`), over the bench `$bench` makes. The expression is
/// evaluated once for each test, so every test starts with a running weave
/// that follows [`WRITTEN`](crate::weave_contract::WRITTEN) and holds no
/// record.
#[macro_export]
macro_rules! weave_contract {
    ($bench:expr) => {
        $crate::weave_contract!(
            $bench;
            weave_calls_health_says_what_runs,
            weave_calls_health_needs_no_token,
            weave_calls_the_weave_is_answered_as_written,
            weave_calls_a_post_is_held_at_the_start_and_a_get_answers_it,
            weave_calls_a_post_to_a_named_state_is_held_there,
            weave_calls_a_patch_answers_the_record_as_it_stands_after,
            weave_calls_the_records_of_one_state_come_in_the_order_first_held,
            weave_key_a_repeated_key_answers_the_same_id_and_makes_no_second_record,
            weave_key_another_key_makes_another_record,
            weave_error_an_id_not_held_is_not_held,
            weave_error_a_state_the_weave_does_not_have_is_no_such_state,
            weave_error_in_trouble_a_call_fails_as_no_token,
            weave_error_in_trouble_a_call_fails_as_unreachable,
            weave_error_in_trouble_a_call_fails_as_timed_out,
            weave_error_in_trouble_a_call_fails_as_unauthorized,
            weave_error_in_trouble_a_call_fails_as_not_held,
            weave_error_in_trouble_a_call_fails_as_no_such_state,
            weave_error_in_trouble_a_call_fails_as_busy,
            weave_error_in_trouble_a_call_fails_as_refused,
            weave_error_in_trouble_a_call_fails_as_too_large,
            weave_error_in_trouble_a_call_fails_as_unreadable,
            weave_timeout_a_call_with_no_answer_fails_and_the_caller_goes_on,
            weave_bounds_a_post_over_a_size_is_too_large_and_nothing_is_kept,
            weave_bounds_a_patch_or_an_id_over_its_size_is_too_large,
            weave_bounds_a_states_name_over_its_size_is_too_large,
            weave_bounds_the_records_of_one_state_are_at_most_a_thousand,
            weave_bounds_an_answer_over_its_size_is_too_large,
        );
    };
    ($bench:expr; $($check:ident),* $(,)?) => {
        $(
            /// One check of the weave port's contract suite
            /// (`WEAVE-contract`); its id is in its name.
            #[test]
            fn $check() {
                $crate::weave_contract::$check(&$bench);
            }
        )*
    };
}
