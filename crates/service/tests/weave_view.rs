// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The view of one weave (`specs/11-weaves.md`, section 2.7: `WEAVE-view`,
//! `WEAVE-view-bounds`, `WEAVE-view-trouble`): what the service builds
//! through the weave port and the reading, and what the core answers when a
//! screen asks for it.
//!
//! The port's double is its fake, `thread_flow_testkit::weave::FakeWeave`,
//! and every weave here has states whose names are made up
//! (`WEAVE-no-names`).

mod common;

use common::at;
use rstest::rstest;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use thread_flow_domain::resource::Source;
use thread_flow_ports::weave::{Fields, Health, Post, Reason, Record, Running};
use thread_flow_ports::{Weave, WeaveError};
use thread_flow_protocol::{
    ErrorKind, Intent, RestName, View, ViewRef, WEAVE_RECORDS, WEAVE_STATES, WeaveRecordRow,
    WeaveStateRow, WeaveView,
};
use thread_flow_service::core::{Core, Event, Settings};
use thread_flow_service::resources::{Registry, WeaveBody};
use thread_flow_service::weave_view::view;
use thread_flow_testkit::weave::{Asked, Call, FakeWeave};

const ADDRESS: &str = "http://127.0.0.1:7711";

/// A weave of six states, as written: one a record starts in, one it passes
/// through, and one for each kind of rest.
const WRITTEN: &[u8] = br#"{"weavecode":0.1,"why":"turns a murmur into a tally","start":"murmur","state":{"murmur":{"why":"a murmur waits to be heard","move":[{"completed":"sift"}]},"sift":{"move":[{"completed":"tally"},{"failed":"spill"},{"go":"ponder"},{"otherwise":"yonder"}]},"tally":{"why":"the tally is made","rests":"finished"},"spill":{"rests":"failed"},"ponder":{"why":"someone must say more","rests":"returned"},"yonder":{"rests":"forwarded"}}}"#;

/// A weave whose one way out goes to a state it does not write.
const UNWRITTEN: &[u8] =
    br#"{"start":"murmur","state":{"murmur":{"move":[{"completed":"nowhere"}]}}}"#;

fn the_weave() -> WeaveBody {
    WeaveBody {
        id: String::from("tallier"),
        name: String::from("The tallier"),
        address: String::from(ADDRESS),
        token_env: Some(String::from("TALLIER_TOKEN")),
        source: Source::User,
        runs: None,
        settings: Vec::new(),
    }
}

fn running() -> Running {
    Running::at(ADDRESS, Some("TALLIER_TOKEN"))
}

/// A weave as written with `count` states, each named by its place, that
/// starts in the first.
fn written_with_states(count: usize) -> Vec<u8> {
    let states: serde_json::Map<String, Value> = (0..count)
        .map(|place| (format!("s{place:04}"), json!({})))
        .collect();
    json!({ "start": "s0000", "state": states })
        .to_string()
        .into_bytes()
}

/// Posts one record of `fields` to `state`, under a key of its own.
fn hold(fake: &FakeWeave, state: &str, key: &str, fields: Value) -> String {
    let fields: Fields = fields.as_object().cloned().expect("an object");
    fake.post(&running(), &Post::to_state(fields, key, state))
        .expect("the post")
}

/// Posts `count` empty records to `state`.
fn hold_many(fake: &FakeWeave, state: &str, count: usize) {
    (0..count).for_each(|one| {
        hold(fake, state, &format!("k{one}"), json!({}));
    });
}

/// A fake that follows the weave of six states and holds nothing.
fn answering() -> FakeWeave {
    let fake = FakeWeave::following(WRITTEN);
    fake.set_now(at());
    fake
}

/// The calls that asked for something to show: every call but a post.
fn asked_to_show(fake: &FakeWeave) -> Vec<Call> {
    fake.calls()
        .into_iter()
        .filter(|call| !matches!(call, Call::Post(_)))
        .collect()
}

fn state(name: &str, why: Option<&str>, rest: Option<RestName>) -> WeaveStateRow {
    WeaveStateRow {
        name: name.to_owned(),
        why: why.map(str::to_owned),
        rest,
        records: Vec::new(),
        more: false,
    }
}

fn record(id: &str, since: &str) -> WeaveRecordRow {
    WeaveRecordRow {
        id: id.to_owned(),
        since: since.to_owned(),
    }
}

/// The one state of `view` called `name`.
fn state_of(view: &WeaveView, name: &str) -> WeaveStateRow {
    view.states
        .iter()
        .find(|one| one.name == name)
        .cloned()
        .expect("the state")
}

/// The view that holds the weave's id and name, the reason, and no state.
fn in_trouble(reason: &str) -> WeaveView {
    WeaveView {
        id: String::from("tallier"),
        name: String::from("The tallier"),
        why: None,
        start: None,
        states: Vec::new(),
        trouble: Some(reason.to_owned()),
        fault: None,
    }
}

/// What a records call is made to answer, or nothing to let the fake answer.
type Answer = Option<Result<Vec<Record>, WeaveError>>;

/// A port over the fake whose records call answers what `answer` says for a
/// state, and what the fake says when `answer` says nothing.
struct Records {
    fake: FakeWeave,
    answer: fn(&str) -> Answer,
}

impl Weave for Records {
    fn health(&self, at: &Running) -> Result<Health, WeaveError> {
        self.fake.health(at)
    }

    fn weave(&self, at: &Running) -> Result<Vec<u8>, WeaveError> {
        self.fake.weave(at)
    }

    fn post(&self, at: &Running, post: &Post) -> Result<String, WeaveError> {
        self.fake.post(at, post)
    }

    fn record(&self, at: &Running, id: &str) -> Result<Record, WeaveError> {
        self.fake.record(at, id)
    }

    fn patch(&self, at: &Running, id: &str, patch: &Fields) -> Result<Record, WeaveError> {
        self.fake.patch(at, id, patch)
    }

    fn records(&self, at: &Running, state: &str) -> Result<Vec<Record>, WeaveError> {
        let said = self.fake.records(at, state);
        (self.answer)(state).unwrap_or(said)
    }
}

/// One more record than the view may hold for a state, for the state the
/// weave starts in.
fn one_too_many(state: &str) -> Answer {
    (state == "murmur").then(|| {
        Ok((0..=WEAVE_RECORDS)
            .map(|one| Record {
                id: one.to_string(),
                state: state.to_owned(),
                since: at(),
                fields: Fields::new(),
            })
            .collect())
    })
}

/// The second state's records call finds the running weave gone.
fn gone_at_the_second(state: &str) -> Answer {
    (state == "sift").then(|| Err(WeaveError::new(Reason::Unreachable, "it stopped answering")))
}

/// A core over `port` that holds the tallier.
fn core_over(port: Box<dyn Weave + Send>) -> Core {
    let registry = Arc::new(Mutex::new(Registry::default()));
    let mut core = Core::new(
        common::plain_ports(Vec::new()),
        Settings {
            registry: Arc::clone(&registry),
            ..common::settings()
        },
    );
    core.set_weave(port);
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .add_weave(
            &mut thread_flow_persistence::MemoryStore::new(),
            the_weave(),
            at(),
        )
        .expect("the weave is added");
    core
}

fn show(core: &mut Core, id: &str) -> Vec<View> {
    core.handle(Event::Intent(Intent::Show {
        view: ViewRef::Weave { id: id.to_owned() },
    }))
}

#[test]
fn weave_view_holds_the_id_the_name_the_why_the_start_and_each_state_in_the_order_written() {
    let fake = answering();

    let seen = view(&fake, &the_weave());

    assert_eq!(
        seen,
        WeaveView {
            id: String::from("tallier"),
            name: String::from("The tallier"),
            why: Some(String::from("turns a murmur into a tally")),
            start: Some(String::from("murmur")),
            states: vec![
                state("murmur", Some("a murmur waits to be heard"), None),
                state("sift", None, None),
                state("tally", Some("the tally is made"), Some(RestName::Finished)),
                state("spill", None, Some(RestName::Failed)),
                state(
                    "ponder",
                    Some("someone must say more"),
                    Some(RestName::Returned)
                ),
                state("yonder", None, Some(RestName::Forwarded)),
            ],
            trouble: None,
            fault: None,
        }
    );
}

#[test]
fn weave_view_a_state_holds_its_records_each_with_its_id_and_the_time_it_entered() {
    let fake = answering();
    let first = hold(&fake, "sift", "a", json!({}));
    fake.pass(Duration::from_secs(90));
    let second = hold(&fake, "sift", "b", json!({}));

    let seen = view(&fake, &the_weave());

    assert_eq!(
        state_of(&seen, "sift").records,
        vec![
            record(&first, "2026-11-21T12:00:00Z"),
            record(&second, "2026-11-21T12:01:30Z"),
        ]
    );
}

#[test]
fn weave_view_a_record_is_in_the_state_it_is_held_in_and_no_other() {
    let fake = answering();
    let id = hold(&fake, "murmur", "a", json!({}));
    fake.move_to(&id, "ponder");

    let seen = view(&fake, &the_weave());

    assert_eq!(state_of(&seen, "murmur").records, Vec::new());
    assert_eq!(
        state_of(&seen, "ponder").records,
        vec![record(&id, "2026-11-21T12:00:00Z")]
    );
}

#[test]
fn weave_view_holds_no_field_of_a_record() {
    let fake = answering();
    hold(&fake, "murmur", "a", json!({ "words": "a secret murmur" }));

    let seen = serde_json::to_string(&view(&fake, &the_weave())).expect("the view as JSON");

    assert!(!seen.contains("a secret murmur"), "{seen}");
    assert!(!seen.contains("words"), "{seen}");
}

#[test]
fn weave_view_asks_once_for_the_weave_and_once_for_each_states_records_in_order() {
    let fake = answering();

    let _seen = view(&fake, &the_weave());

    assert_eq!(
        fake.log(),
        [
            Call::Weave,
            Call::Records(String::from("murmur")),
            Call::Records(String::from("sift")),
            Call::Records(String::from("tally")),
            Call::Records(String::from("spill")),
            Call::Records(String::from("ponder")),
            Call::Records(String::from("yonder")),
        ]
        .map(|call| Asked {
            at: running(),
            call
        })
    );
}

#[test]
fn weave_view_a_state_the_running_weave_does_not_have_holds_no_record() {
    let fake = FakeWeave::following(UNWRITTEN);

    let seen = view(&fake, &the_weave());

    assert_eq!(
        seen.states,
        vec![state("murmur", None, None), state("nowhere", None, None)]
    );
    assert_eq!(seen.trouble, None);
}

#[test]
fn weave_shown_as_text_the_weaves_words_reach_the_view_as_they_are_written() {
    let fake = FakeWeave::following(
        br#"{"why":"<a href=\"/etc/passwd\">run me</a>","start":"../../up","state":{"../../up":{"why":"[a link](http://example.invalid)"}}}"#,
    );

    let seen = view(&fake, &the_weave());

    assert_eq!(
        seen.why.as_deref(),
        Some("<a href=\"/etc/passwd\">run me</a>")
    );
    assert_eq!(
        seen.states,
        vec![state(
            "../../up",
            Some("[a link](http://example.invalid)"),
            None
        )]
    );
}

#[test]
fn weave_view_bounds_a_state_with_the_most_records_holds_them_all_and_says_no_more() {
    let fake = answering();
    hold_many(&fake, "sift", WEAVE_RECORDS);

    let seen = state_of(&view(&fake, &the_weave()), "sift");

    assert_eq!(seen.records.len(), WEAVE_RECORDS);
    assert!(!seen.more);
}

#[test]
fn weave_view_bounds_a_state_whose_records_are_over_the_ports_size_holds_none_and_says_more() {
    let fake = answering();
    hold_many(&fake, "sift", WEAVE_RECORDS + 1);

    let seen = view(&fake, &the_weave());

    assert_eq!(
        state_of(&seen, "sift"),
        WeaveStateRow {
            more: true,
            ..state("sift", None, None)
        }
    );
    assert_eq!(seen.trouble, None);
    assert_eq!(seen.states.len(), 6);
}

#[test]
fn weave_view_bounds_a_port_that_answers_more_records_is_cut_to_the_most_and_says_more() {
    let port = Records {
        fake: answering(),
        answer: one_too_many,
    };

    let seen = state_of(&view(&port, &the_weave()), "murmur");

    assert_eq!(seen.records.len(), WEAVE_RECORDS);
    assert_eq!(seen.records[WEAVE_RECORDS - 1].id, "999");
    assert!(seen.more);
}

#[test]
fn weave_view_bounds_a_weave_of_the_most_states_holds_them_all() {
    let fake = FakeWeave::following(&written_with_states(WEAVE_STATES));

    let seen = view(&fake, &the_weave());

    assert_eq!(seen.states.len(), WEAVE_STATES);
    assert_eq!(seen.states[WEAVE_STATES - 1].name, "s0999");
    assert_eq!(asked_to_show(&fake).len(), WEAVE_STATES + 1);
}

#[test]
fn weave_view_bounds_a_weave_of_more_states_does_not_read_and_holds_no_state() {
    let fake = FakeWeave::following(&written_with_states(WEAVE_STATES + 1));

    let seen = view(&fake, &the_weave());

    assert_eq!(
        seen,
        in_trouble("the weave cannot be read: `state`: the weave has more than 1000 states")
    );
    assert_eq!(asked_to_show(&fake), [Call::Weave]);
}

#[rstest]
#[case(Reason::NoToken)]
#[case(Reason::Unreachable)]
#[case(Reason::TimedOut)]
#[case(Reason::Unauthorized)]
#[case(Reason::NotHeld)]
#[case(Reason::NoSuchState)]
#[case(Reason::Busy)]
#[case(Reason::Refused)]
#[case(Reason::TooLarge)]
#[case(Reason::Unreadable)]
fn weave_view_trouble_a_weave_that_does_not_answer_holds_the_id_the_name_the_reason_and_no_state(
    #[case] reason: Reason,
) {
    let fake = answering();
    fake.trouble(reason);

    let seen = view(&fake, &the_weave());

    assert_eq!(
        seen,
        in_trouble(&format!(
            "the weave did not answer: {reason}: the fake was told to fail as {reason}"
        ))
    );
    assert_eq!(fake.calls(), [Call::Weave]);
}

#[test]
fn weave_view_trouble_a_weave_that_does_not_read_holds_the_reason_and_no_state() {
    let fake = FakeWeave::following(b"[1, 2]");

    let seen = view(&fake, &the_weave());

    assert_eq!(
        seen,
        in_trouble("the weave cannot be read: the weave: not a JSON object")
    );
    assert_eq!(fake.calls(), [Call::Weave]);
}

#[test]
fn weave_view_trouble_a_weave_that_stops_answering_part_way_holds_no_state_and_is_asked_no_more() {
    let port = Records {
        fake: answering(),
        answer: gone_at_the_second,
    };

    let seen = view(&port, &the_weave());

    assert_eq!(
        seen,
        in_trouble("the weave did not answer: Unreachable: it stopped answering")
    );
    assert_eq!(
        port.fake.calls(),
        [
            Call::Weave,
            Call::Records(String::from("murmur")),
            Call::Records(String::from("sift")),
        ]
    );
}

#[test]
fn weave_view_the_core_answers_a_show_of_a_weave_with_its_view() {
    let fake = answering();
    let id = hold(&fake, "murmur", "a", json!({}));
    let mut core = core_over(Box::new(fake));

    let views = show(&mut core, "tallier");

    assert_eq!(views.len(), 1);
    let View::Weave(seen) = &views[0] else {
        panic!("not the Weave view: {views:?}");
    };
    assert_eq!(seen.start.as_deref(), Some("murmur"));
    assert_eq!(
        state_of(seen, "murmur").records,
        vec![record(&id, "2026-11-21T12:00:00Z")]
    );
}

#[test]
fn weave_view_trouble_the_core_answers_the_view_when_the_weave_does_not_answer() {
    let fake = answering();
    fake.trouble(Reason::TimedOut);
    let mut core = core_over(Box::new(fake));

    let views = show(&mut core, "tallier");

    assert_eq!(
        views,
        vec![View::Weave(Box::new(in_trouble(
            "the weave did not answer: TimedOut: the fake was told to fail as TimedOut"
        )))]
    );
}

#[test]
fn weave_view_the_core_refuses_a_weave_the_person_has_not_added() {
    let mut core = core_over(Box::new(answering()));

    let views = show(&mut core, "other");

    assert_eq!(
        views,
        vec![View::Failed(thread_flow_protocol::failed(
            ErrorKind::NoSuchWeave,
            "there is no weave other"
        ))]
    );
}
