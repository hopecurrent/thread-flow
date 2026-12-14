// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What one read of a waiting card's record shows, and what the core does
//! with it (`specs/11-weaves.md`, section 2.5: `WEAVE-ask-again`,
//! `WEAVE-ask-backoff`, `WEAVE-ask-trouble`, `WEAVE-ask-gone`,
//! `WEAVE-ask-moving`), with `WEAVE-record-outside`.
//!
//! The weave's states have made-up names, and no code under test names one
//! (`WEAVE-no-names`). The loop that makes the reads is the server's, and
//! its tests are in `crates/server/tests/asking.rs`.

mod common;

use common::{Kit, kit};
use rstest::rstest;
use serde_json::json;
use std::time::{Duration, SystemTime};
use thread_flow_domain::assignment::{AssignmentLedger, AssignmentState};
use thread_flow_domain::graph::TaskId;
use thread_flow_ports::WeaveError;
use thread_flow_ports::weave::{Fields, Reason, Record, Running};
use thread_flow_protocol::{DoerChoice, Intent, Part, View};
use thread_flow_service::core::Event;
use thread_flow_service::resources::Registry;
use thread_flow_service::weave_reading::{Rest, read};
use thread_flow_service::weaves::{
    Backoff, RecordRead, Rested, Seen, Sent, Waiting, failed_read, seen, trouble, waiting,
};
use thread_flow_testkit::weave::FakeWeave;

const ADDRESS: &str = "http://127.0.0.1:7744";

/// A weave whose states have made-up names: one a record moves through, one
/// for each kind of rest, and one that says no `rests` and has no way out.
const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "start": "larch",
  "state": {
    "larch": { "why": "It dries.", "move": [{ "completed": "rowan" }, { "failed": "alder" }] },
    "rowan": { "why": "It is planed.", "rests": "finished" },
    "alder": { "rests": "failed" },
    "hazel": { "why": "It is sent back.", "rests": "returned" },
    "birch": { "rests": "forwarded" },
    "yew": {}
  }
}"#;

fn record_in(state: &str) -> Record {
    Record {
        id: String::from("r1"),
        state: state.to_owned(),
        since: SystemTime::UNIX_EPOCH,
        fields: fields(),
    }
}

fn fields() -> Fields {
    let mut fields = Fields::new();
    fields.insert(String::from("grain"), json!("straight"));
    fields
}

fn rested(state: &str, rest: Option<Rest>, why: Option<&str>) -> Seen {
    Seen::Resting(Rested {
        state: state.to_owned(),
        rest,
        why: why.map(str::to_owned),
        fields: fields(),
    })
}

fn moving() -> Seen {
    Seen::Moving {
        state: String::from("larch"),
        why: Some(String::from("It dries.")),
    }
}

/// A core over a fake running weave, added under the id `mill`, whose one
/// card was sent to it and waits on the record.
fn waiting_card() -> (Kit, FakeWeave, u64) {
    let mut kit = kit();
    let fake = FakeWeave::following(WRITTEN);
    kit.core.set_weave(Box::new(fake.clone()));
    kit.intent(common::add_weave("mill", ADDRESS, None));
    let card = kit.new_card("plane the board", DoerChoice::Person, &[]);
    kit.intent(Intent::SendToWeave {
        card,
        weave: String::from("mill"),
    });
    (kit, fake, card)
}

fn record_id(fake: &FakeWeave) -> String {
    fake.held().remove(0).id
}

/// Tells the core what a read of the card's record showed.
fn tell(kit: &mut Kit, fake: &FakeWeave, card: u64, seen: Seen) -> Vec<View> {
    kit.core.handle(Event::Record(RecordRead {
        card,
        weave: String::from("mill"),
        record: record_id(fake),
        seen,
    }))
}

/// A desk whose card's record was read and showed `seen`.
fn told(seen: Seen) -> (Kit, FakeWeave, u64) {
    let (mut kit, fake, card) = waiting_card();
    tell(&mut kit, &fake, card, seen);
    (kit, fake, card)
}

fn assignment(kit: &Kit, card: u64) -> Option<AssignmentState> {
    AssignmentLedger::replay(&kit.store.appended())
        .expect("the ledger")
        .assignment(TaskId::numbered(card))
        .map(thread_flow_domain::assignment::Assignment::state)
}

/// `WEAVE-ask-moving`: a record in a state with a way out is moving, with
/// the state's name and its `why`.
#[test]
fn weave_ask_moving_a_record_in_a_state_that_is_not_resting_is_moving() {
    let reading = read(WRITTEN).expect("the reading");

    let shown = seen(&reading, &record_in("larch"));

    assert_eq!(shown, moving());
}

/// `WEAVE-ask-again`, `WEAVE-no-names`: a record in a resting state is at
/// rest, with the kind of rest the weave says, by the reading alone.
#[rstest]
#[case("rowan", Some(Rest::Finished), Some("It is planed."))]
#[case("alder", Some(Rest::Failed), None)]
#[case("hazel", Some(Rest::Returned), Some("It is sent back."))]
#[case("birch", Some(Rest::Forwarded), None)]
#[case("yew", None, None)]
fn weave_ask_again_a_record_in_a_resting_state_is_at_rest_with_its_kind_of_rest(
    #[case] state: &str,
    #[case] rest: Option<Rest>,
    #[case] why: Option<&str>,
) {
    let reading = read(WRITTEN).expect("the reading");

    let shown = seen(&reading, &record_in(state));

    assert_eq!(shown, rested(state, rest, why));
}

/// `WEAVE-ask-trouble`: a record in a state the weave as written does not
/// hold is trouble, as an answer that cannot be read.
#[test]
fn weave_ask_trouble_a_record_in_a_state_the_reading_does_not_hold_is_trouble() {
    let reading = read(WRITTEN).expect("the reading");

    let shown = seen(&reading, &record_in("cedar"));

    assert!(
        matches!(&shown, Seen::Trouble { reason, .. } if reason == "Unreadable"),
        "{shown:?}"
    );
}

/// `WEAVE-ask-gone`: a read that fails as `NotHeld` shows the record gone.
#[test]
fn weave_ask_gone_a_read_that_fails_as_not_held_shows_the_record_gone() {
    let err = WeaveError::new(Reason::NotHeld, "no record is held");

    assert_eq!(failed_read(&err), Seen::Gone);
}

/// `WEAVE-ask-trouble`: a read that fails for any other reason is trouble
/// that names the reason.
#[rstest]
fn weave_ask_trouble_a_read_that_fails_for_another_reason_is_trouble_with_the_reason(
    #[values(
        Reason::NoToken,
        Reason::Unreachable,
        Reason::TimedOut,
        Reason::Unauthorized,
        Reason::NoSuchState,
        Reason::Busy,
        Reason::Refused,
        Reason::TooLarge,
        Reason::Unreadable
    )]
    reason: Reason,
) {
    let err = WeaveError::new(reason, "the words");

    assert_eq!(failed_read(&err), trouble(reason, "the words"));
}

/// The word of each case is fixed, for a trace line.
#[rstest]
#[case(moving(), "moving")]
#[case(rested("yew", None, None), "resting")]
#[case(trouble(Reason::TimedOut, "late"), "trouble")]
#[case(Seen::Gone, "gone")]
fn weave_ask_again_each_case_of_a_read_has_its_fixed_word(#[case] seen: Seen, #[case] word: &str) {
    assert_eq!(seen.word(), word);
}

/// `WEAVE-ask-backoff`: the time to the next read is two seconds, doubles
/// after each read that shows no change, and stops at sixty.
#[rstest]
#[case(0, 2)]
#[case(1, 4)]
#[case(2, 8)]
#[case(3, 16)]
#[case(4, 32)]
#[case(5, 60)]
#[case(9, 60)]
fn weave_ask_backoff_the_time_doubles_from_two_seconds_to_a_cap_of_sixty(
    #[case] unchanged: usize,
    #[case] seconds: u64,
) {
    let mut backoff = Backoff::default();

    std::iter::repeat_n((), unchanged).for_each(|()| backoff.unchanged());

    assert_eq!(backoff.wait(), Duration::from_secs(seconds));
}

/// `WEAVE-ask-backoff`: a change starts the time again at two seconds.
#[test]
fn weave_ask_backoff_a_change_starts_the_time_again_at_two_seconds() {
    let mut backoff = Backoff::default();
    backoff.unchanged();
    backoff.unchanged();

    backoff.changed();

    assert_eq!(backoff.wait(), Duration::from_secs(2));
}

/// `WEAVE-ask-again`: the core answers the card that waits on a record,
/// with its two ids and the running weave to ask.
#[test]
fn weave_ask_again_the_core_names_each_card_that_waits_on_a_record() {
    let (mut kit, fake, card) = waiting_card();

    let waits = kit.core.weave_waits();

    assert_eq!(
        waits,
        [Waiting {
            card,
            sent: Sent {
                weave: String::from("mill"),
                record: record_id(&fake),
            },
            at: Running::at(ADDRESS, None),
            since: common::at(),
        }]
    );
}

/// `WEAVE-ask-again`: with no event between, the core answers who waits
/// without reading the store again.
#[test]
fn weave_ask_again_who_waits_is_kept_between_events() {
    let (mut kit, _fake, _card) = waiting_card();
    kit.core.weave_waits();
    let before = kit.store.reads();

    kit.core.weave_waits();

    assert_eq!(kit.store.reads(), before);
}

/// `WEAVE-ask-again`: a card whose wait ended is no longer named, so its
/// record is read no more.
#[test]
fn weave_ask_again_a_card_whose_wait_ended_is_no_longer_named() {
    let (mut kit, _fake, _card) = told(Seen::Gone);

    let waits = kit.core.weave_waits();

    assert_eq!(waits, []);
}

/// `WEAVE-ask-again`: who waits is kept only until the next event that may
/// end a wait: a card named before the read that ended its wait is not
/// named after it.
#[test]
fn weave_ask_again_who_waits_is_read_again_after_an_event_that_ends_a_wait() {
    let (mut kit, fake, card) = waiting_card();
    kit.core.weave_waits();
    tell(&mut kit, &fake, card, Seen::Gone);

    let waits = kit.core.weave_waits();

    assert_eq!(waits, []);
}

/// `WEAVE-ask-again`: a store that cannot be read names no card.
#[test]
fn weave_ask_again_a_store_that_cannot_be_read_names_no_card() {
    let (mut kit, _fake, _card) = waiting_card();
    kit.core.handle(Event::Poll);
    kit.store.fail_reads(true);

    let waits = kit.core.weave_waits();

    assert_eq!(waits, []);
}

/// `WEAVE-ask-again`: a wait whose weave the registry does not hold is left
/// out: there is no address to ask.
#[test]
fn weave_ask_again_a_wait_whose_weave_the_registry_does_not_hold_is_left_out() {
    let (kit, _fake, _card) = waiting_card();
    let ledger = AssignmentLedger::replay(&kit.store.appended()).expect("the ledger");

    let waits = waiting(&ledger, &Registry::default());

    assert_eq!(waits, []);
}

/// `WEAVE-ask-tell`: a read belongs to its card's strand.
#[test]
fn weave_ask_tell_a_read_belongs_to_its_cards_strand() {
    let event = Event::Record(RecordRead {
        card: 6,
        weave: String::from("mill"),
        record: String::from("r1"),
        seen: Seen::Gone,
    });

    assert_eq!(event.card(), Some(6));
}

/// `WEAVE-ask-moving`: a moving record keeps the card waiting.
#[test]
fn weave_ask_moving_a_moving_record_keeps_the_card_waiting() {
    let (kit, _fake, card) = told(moving());

    assert_eq!(assignment(&kit, card), Some(AssignmentState::Waiting));
}

/// `WEAVE-ask-moving`: the card's view shows the state's name and its
/// `why`.
#[test]
fn weave_ask_moving_the_cards_view_shows_the_states_name_and_its_why() {
    let (mut kit, _fake, card) = told(moving());

    let shown = kit.card(card).weave.expect("the record");

    assert_eq!(
        (shown.state.as_deref(), shown.why.as_deref()),
        (Some("larch"), Some("It dries."))
    );
}

/// `WEAVE-ask-moving`: the screens are told once that the record moved, and
/// not again while it shows the same.
#[test]
fn weave_ask_moving_the_screens_are_told_of_a_change_and_not_of_the_same_again() {
    let (mut kit, fake, card) = waiting_card();

    let first = tell(&mut kit, &fake, card, moving());
    let again = tell(&mut kit, &fake, card, moving());

    assert_eq!((first, again), (vec![View::Changed], Vec::new()));
}

/// `WEAVE-record-outside`: what a read showed is written to no entry and
/// kept in no setting.
#[rstest]
#[case(moving())]
#[case(trouble(Reason::Unreachable, "no connection"))]
fn weave_record_outside_a_read_of_a_waiting_record_writes_nothing(#[case] seen: Seen) {
    let (mut kit, fake, card) = waiting_card();
    let before = (kit.store.changes(), kit.store.kept_settings());

    tell(&mut kit, &fake, card, seen);

    assert_eq!((kit.store.changes(), kit.store.kept_settings()), before);
}

/// `WEAVE-ask-trouble`: trouble keeps the card waiting and shows its reason
/// in the card's view.
#[rstest]
fn weave_ask_trouble_trouble_keeps_the_card_waiting_and_shows_its_reason(
    #[values(
        Reason::NoToken,
        Reason::Unreachable,
        Reason::TimedOut,
        Reason::Unauthorized,
        Reason::TooLarge,
        Reason::Unreadable
    )]
    reason: Reason,
) {
    let (mut kit, _fake, card) = told(trouble(reason, "the words"));

    let shown = kit.card(card).weave.expect("the record").trouble;

    assert_eq!(shown, Some(format!("{}: the words", reason.word())));
    assert_eq!(assignment(&kit, card), Some(AssignmentState::Waiting));
}

/// `WEAVE-ask-trouble`: trouble leaves the state the record was last seen
/// in on the view.
#[test]
fn weave_ask_trouble_trouble_leaves_the_state_last_seen_on_the_view() {
    let (mut kit, fake, card) = told(moving());

    tell(&mut kit, &fake, card, trouble(Reason::TimedOut, "late"));

    assert_eq!(
        kit.card(card).weave.expect("the record").state.as_deref(),
        Some("larch")
    );
}

/// `WEAVE-ask-trouble`: the reason shows until a read answers, and no
/// longer.
#[test]
fn weave_ask_trouble_the_reason_shows_until_a_read_answers() {
    let (mut kit, fake, card) = told(trouble(Reason::TimedOut, "late"));

    tell(&mut kit, &fake, card, moving());

    assert_eq!(kit.card(card).weave.expect("the record").trouble, None);
}

/// `WEAVE-ask-gone`: a record no longer held wakes the assignment to
/// `failed`.
#[test]
fn weave_ask_gone_a_record_no_longer_held_wakes_the_assignment_to_failed() {
    let (mut kit, _fake, card) = told(Seen::Gone);

    assert_eq!(assignment(&kit, card), Some(AssignmentState::Failed));
    assert_eq!(kit.card(card).wait, None);
}

/// `WEAVE-ask-gone`, `WEAVE-wait`: after a restart the wait still names the
/// record, so a read that finds it gone still ends the wait failed.
#[test]
fn weave_ask_gone_after_a_restart_a_record_no_longer_held_still_ends_the_wait() {
    let (kit, fake, card) = waiting_card();
    let mut again = common::reopened(common::settings(), &kit);

    tell(&mut again, &fake, card, Seen::Gone);

    assert_eq!(again.card(card).wait, None);
}

/// `WEAVE-ask-gone`: the fault names the weave and the record id.
#[test]
fn weave_ask_gone_the_fault_names_the_weave_and_the_record_id() {
    let (mut kit, fake, card) = told(Seen::Gone);

    let (part, on, text) = kit.faults().remove(0);

    assert_eq!((part, on), (Part::Run, Some(card)));
    assert!(
        text.contains("mill") && text.contains(&record_id(&fake)),
        "{text}"
    );
}

/// `WEAVE-ask-again`: a record at rest ends the card's wait on it, and the
/// card's view shows the state it rests in. What each kind of rest then
/// does is in `crates/service/tests/weave_rests.rs`.
#[rstest]
#[case("rowan", Some(Rest::Finished))]
#[case("alder", Some(Rest::Failed))]
#[case("hazel", Some(Rest::Returned))]
#[case("birch", Some(Rest::Forwarded))]
#[case("yew", None)]
fn weave_ask_again_a_record_at_rest_ends_the_wait_on_it(
    #[case] state: &str,
    #[case] rest: Option<Rest>,
) {
    let (mut kit, _fake, card) = told(rested(state, rest, None));

    assert_eq!(kit.core.weave_waits(), Vec::new());
    assert_eq!(
        kit.card(card).weave.expect("the record").state.as_deref(),
        Some(state)
    );
}

/// `WEAVE-ask-tell`: a read of a record the card does not wait on changes
/// nothing: another record, a card that waits no more, and no such card.
#[rstest]
#[case(0, "another-record")]
#[case(7, "r1")]
fn weave_ask_tell_a_read_no_wait_names_changes_nothing(#[case] off: u64, #[case] record: &str) {
    let (mut kit, _fake, card) = waiting_card();
    let before = kit.store.changes();

    let views = kit.core.handle(Event::Record(RecordRead {
        card: card + off,
        weave: String::from("mill"),
        record: record.to_owned(),
        seen: Seen::Gone,
    }));

    assert_eq!((views, kit.store.changes()), (Vec::new(), before));
}

/// `WEAVE-ask-tell`: a second read that says the record is gone, after the
/// wait ended, changes nothing.
#[test]
fn weave_ask_tell_a_read_after_the_wait_ended_changes_nothing() {
    let (mut kit, fake, card) = told(Seen::Gone);
    let before = kit.store.changes();

    let views = tell(&mut kit, &fake, card, Seen::Gone);

    assert_eq!((views, kit.store.changes()), (Vec::new(), before));
}

/// `WEAVE-ask-gone`: a wake the store refuses is a fault, and the card
/// keeps waiting.
#[test]
fn weave_ask_gone_a_wake_the_store_refuses_is_a_fault() {
    let (mut kit, fake, card) = waiting_card();
    kit.store.fail_appends_after(0);

    tell(&mut kit, &fake, card, Seen::Gone);

    let (part, on, _text) = kit.faults().remove(0);
    assert_eq!((part, on), (Part::Run, Some(card)));
    assert_eq!(assignment(&kit, card), Some(AssignmentState::Waiting));
}
