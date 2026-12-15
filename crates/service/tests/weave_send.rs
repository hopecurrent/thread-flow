// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card sends its words down to a weave (`specs/11-weaves.md`, section
//! 2.4: `WEAVE-send-intent`, `WEAVE-send`, `WEAVE-send-words`,
//! `WEAVE-send-key`, `WEAVE-send-failed`, `WEAVE-record-outside`).
//!
//! The port's double is its fake, `thread_flow_testkit::weave::FakeWeave`,
//! following a weave whose states' names are made up (`WEAVE-no-names`).

mod common;

use common::{Kit, by, kit, kit_up};
use rstest::rstest;
use std::time::Duration;
use thread_flow_domain::assignment::{WaitOn, WakeTo};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_ports::Store;
use thread_flow_ports::weave::{Post, Reason, Running};
use thread_flow_protocol::{
    DoerChoice, ErrorKind, Failed, Intent, Part, View, WeaveChoice, WeaveRecordView, parse_intent,
};
use thread_flow_service::assignments;
use thread_flow_service::core::Event;
use thread_flow_service::weaves::{STATEMENT, nth_send, send_key, words};
use thread_flow_testkit::weave::{Call, FakeWeave};

const ADDRESS: &str = "http://127.0.0.1:7722";
const TOKEN: &str = "MILL_TOKEN";
const WORDS: &str = "sort the letters by day";

/// A weave of two made-up states, as written.
const WRITTEN: &[u8] =
    br#"{"weavecode":0.1,"start":"quince","state":{"quince":{"move":[{"completed":"medlar"}]},"medlar":{"rests":"finished"}}}"#;

/// A core over a fake running weave, added to Settings under the id `mill`,
/// with one card of the person's that says [`WORDS`].
fn desk_over(mut kit: Kit) -> (Kit, FakeWeave, u64) {
    let fake = FakeWeave::following(WRITTEN);
    kit.core.set_weave(Box::new(fake.clone()));
    kit.intent(common::add_weave("mill", ADDRESS, Some(TOKEN)));
    let card = kit.new_card(WORDS, DoerChoice::Person, &[]);
    (kit, fake, card)
}

fn desk() -> (Kit, FakeWeave, u64) {
    desk_over(kit())
}

fn send(kit: &mut Kit, card: u64, weave: &str) -> Vec<View> {
    kit.intent(Intent::SendToWeave {
        card,
        weave: weave.to_owned(),
    })
}

/// A desk whose card was sent to the weave once.
fn sent() -> (Kit, FakeWeave, u64) {
    let (mut kit, fake, card) = desk();
    send(&mut kit, card, "mill");
    (kit, fake, card)
}

/// Every post the fake got, in order.
fn posts(fake: &FakeWeave) -> Vec<Post> {
    fake.calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::Post(post) => Some(post),
            _ => None,
        })
        .collect()
}

fn keys(fake: &FakeWeave) -> Vec<String> {
    posts(fake).into_iter().map(|post| post.key).collect()
}

fn failure_of(views: Vec<View>) -> Failed {
    views
        .into_iter()
        .find_map(|view| match view {
            View::Failed(failed) => Some(failed),
            _ => None,
        })
        .expect("the Failed view")
}

/// The card's assignment enters a wait on the world, as entries in the store.
fn enter_a_wait(kit: &Kit, card: u64) {
    let id = TaskId::numbered(card);
    let mut store = kit.store.clone();
    let mut board = thread_flow_service::cards::load(&store).expect("the board");
    assignments::ensure_running(&mut store, &mut board, Writer::Person, common::at(), id)
        .expect("running");
    assignments::wait(
        &mut store,
        &mut board,
        Writer::Person,
        common::at(),
        id,
        WaitOn::World {
            what: String::from("the tide"),
        },
        Some(common::at() + Duration::from_secs(60)),
        None,
    )
    .expect("the wait");
}

/// The card's wait ends: its assignment wakes to finished.
fn wake(kit: &Kit, card: u64) {
    let mut store = kit.store.clone();
    let wake = Change::Wake {
        card: TaskId::numbered(card),
        to: WakeTo::Finished,
    };
    store.append(&by(Writer::Person, wake)).expect("the wake");
}

fn waits(card: u64) -> Entry {
    by(
        Writer::Person,
        Change::Wait {
            card: TaskId::numbered(card),
            on: WaitOn::Person {
                who: String::from("the owner"),
            },
            deadline: None,
            next_check: Some(Duration::from_secs(60)),
        },
    )
}

/// `WEAVE-send`: a send is exactly one post, to the weave's start.
#[test]
fn weave_send_makes_exactly_one_post_to_the_weaves_start_under_the_first_key() {
    let (_kit, fake, card) = sent();

    let after_the_add = fake.calls().split_off(1);

    assert_eq!(
        after_the_add,
        [Call::Post(Post::to_start(
            words(WORDS),
            &send_key(TaskId::numbered(card), 0)
        ))]
    );
}

/// `WEAVE-send-words`: the record holds the card's statement and no other
/// field.
#[test]
fn weave_send_words_the_record_holds_the_cards_statement_and_nothing_else() {
    let (_kit, fake, _card) = sent();

    let record = serde_json::Value::Object(posts(&fake).remove(0).record);

    assert_eq!(record, serde_json::json!({ STATEMENT: WORDS }));
}

/// `WEAVE-send`: the post goes to the running weave the registry names.
#[test]
fn weave_send_posts_to_the_running_weave_the_weave_names() {
    let (_kit, fake, _card) = sent();

    let last = fake.log().pop().expect("the post");

    assert_eq!(last.at, Running::at(ADDRESS, Some(TOKEN)));
}

/// `WEAVE-send`: the service keeps the weave's id and the record id, and the
/// card's view shows them.
#[test]
fn weave_send_keeps_the_weaves_id_and_the_record_id() {
    let (mut kit, fake, card) = sent();

    let kept = kit.card(card).weave;

    assert_eq!(
        kept,
        Some(WeaveRecordView {
            weave: String::from("mill"),
            record: fake.held().remove(0).id,
            waits: true,
            ..WeaveRecordView::default()
        })
    );
}

/// `WEAVE-send-intent`: the card's view holds every weave the person has
/// added, by id and name, so the card's screen can offer the send.
#[test]
fn weave_send_intent_the_cards_view_holds_each_weave_the_person_added() {
    let (mut kit, _fake, card) = desk();
    kit.intent(common::add_weave("kiln", "http://127.0.0.1:7723", None));

    let weaves = kit.card(card).weaves;

    assert_eq!(
        weaves,
        [
            WeaveChoice {
                id: String::from("kiln"),
                name: String::from("KILN"),
            },
            WeaveChoice {
                id: String::from("mill"),
                name: String::from("MILL"),
            },
        ]
    );
}

/// `WEAVE-send-intent`: with no weave added, the card's view holds none, and
/// its JSON says nothing of weaves.
#[test]
fn weave_send_intent_a_card_with_no_weave_added_names_none() {
    let mut kit = kit();
    let card = kit.new_card(WORDS, DoerChoice::Person, &[]);

    let view = kit.card(card);

    let json = serde_json::to_value(&view).expect("the view as JSON");
    assert_eq!((view.weaves, json.get("weaves")), (Vec::new(), None));
}

/// `WEAVE-wait`: a card whose wait is on something else does not say it
/// waits on the record it was sent as before.
#[test]
fn weave_wait_a_card_that_waits_on_something_else_does_not_wait_on_its_record() {
    let (mut kit, _fake, card) = sent();
    wake(&kit, card);
    enter_a_wait(&kit, card);

    let record = kit
        .card(card)
        .weave
        .expect("the record the card was sent as");

    assert!(!record.waits);
}

/// `WEAVE-record-outside`: a send writes assignment entries and nothing of
/// the record.
#[test]
fn weave_record_outside_a_send_writes_only_assignment_entries() {
    let (mut kit, _fake, card) = desk();
    let before = kit.store.changes().len();

    send(&mut kit, card, "mill");

    let written = kit.store.changes().split_off(before);
    assert_eq!(
        written
            .iter()
            .map(Change::is_assignment)
            .collect::<Vec<_>>(),
        [true, true, true, true]
    );
}

/// `WEAVE-record-outside`: a send keeps no setting.
#[test]
fn weave_record_outside_a_send_keeps_no_setting() {
    let (mut kit, _fake, card) = desk();
    let before = kit.store.kept_settings();

    send(&mut kit, card, "mill");

    assert_eq!(kit.store.kept_settings(), before);
}

/// `WEAVE-send-key`: a send tried again after its post failed carries the
/// same key.
#[test]
fn weave_send_key_a_send_tried_again_carries_the_same_key() {
    let (mut kit, fake, card) = desk();
    fake.trouble(Reason::Unreachable);
    send(&mut kit, card, "mill");
    fake.calm();

    send(&mut kit, card, "mill");

    let first = send_key(TaskId::numbered(card), 0);
    assert_eq!(keys(&fake), [first.clone(), first]);
}

/// `WEAVE-send-key`: a new send of the same card, after the wait of the one
/// before, carries a different key.
#[test]
fn weave_send_key_a_new_send_of_the_same_card_carries_a_different_key() {
    let (mut kit, fake, card) = sent();
    wake(&kit, card);

    send(&mut kit, card, "mill");

    let id = TaskId::numbered(card);
    assert_eq!(keys(&fake), [send_key(id, 0), send_key(id, 1)]);
}

/// `WEAVE-send-key`: the key is a function of the card and of which send it
/// is.
#[rstest]
#[case(0, 0, "card-0-send-0")]
#[case(0, 1, "card-0-send-1")]
#[case(7, 0, "card-7-send-0")]
#[case(7, 12, "card-7-send-12")]
fn weave_send_key_is_a_function_of_the_card_and_of_which_send_it_is(
    #[case] card: u64,
    #[case] nth: usize,
    #[case] key: &str,
) {
    assert_eq!(send_key(TaskId::numbered(card), nth), key);
}

/// `WEAVE-send-key`: which send it is counts the waits of that card alone.
#[rstest]
#[case(&[], 0)]
#[case(&[3], 1)]
#[case(&[3, 3], 2)]
#[case(&[4, 3, 5], 1)]
#[case(&[4, 5], 0)]
fn weave_send_key_which_send_it_is_counts_the_waits_the_card_entered(
    #[case] waiting: &[u64],
    #[case] nth: usize,
) {
    let entries: Vec<Entry> = waiting.iter().copied().map(waits).collect();

    assert_eq!(nth_send(&entries, TaskId::numbered(3)), nth);
}

/// `WEAVE-send-failed`: a post that fails is refused with the reason, for
/// each reason of `WEAVE-error`.
#[rstest]
fn weave_send_failed_a_post_that_fails_answers_a_failure_that_names_the_reason(
    #[values(
        Reason::NoToken,
        Reason::Unreachable,
        Reason::TimedOut,
        Reason::Unauthorized,
        Reason::NotHeld,
        Reason::NoSuchState,
        Reason::Busy,
        Reason::Refused,
        Reason::TooLarge,
        Reason::Unreadable
    )]
    reason: Reason,
) {
    let (mut kit, fake, card) = desk();
    fake.trouble(reason);

    let failure = failure_of(send(&mut kit, card, "mill"));

    assert_eq!(failure.error, ErrorKind::Refused);
    assert!(failure.text.contains(reason.word()), "{}", failure.text);
}

/// `WEAVE-send-failed`: the failure is a fault among the card's faults.
#[test]
fn weave_send_failed_a_post_that_fails_is_a_fault_on_the_card_that_names_the_reason() {
    let (mut kit, fake, card) = desk();
    fake.trouble(Reason::TimedOut);

    send(&mut kit, card, "mill");

    let (part, on, text) = kit.faults().remove(0);
    assert_eq!((part, on), (Part::Run, Some(card)));
    assert!(text.contains("TimedOut") && text.contains("mill"), "{text}");
}

/// `WEAVE-send-failed`: no record id is kept.
#[test]
fn weave_send_failed_a_post_that_fails_keeps_no_record_id() {
    let (mut kit, fake, card) = desk();
    fake.trouble(Reason::Unauthorized);

    send(&mut kit, card, "mill");

    assert_eq!(kit.card(card).weave, None);
}

/// `WEAVE-send-failed`: no wait is entered, and no entry is written.
#[test]
fn weave_send_failed_a_post_that_fails_enters_no_wait_and_writes_no_entry() {
    let (mut kit, fake, card) = desk();
    fake.trouble(Reason::Unreachable);
    let before = kit.store.changes();

    send(&mut kit, card, "mill");

    assert_eq!(kit.store.changes(), before);
    assert_eq!(kit.card(card).wait, None);
}

/// `WEAVE-send-intent`: a card that does not exist is refused, and nothing
/// is posted.
#[test]
fn weave_send_intent_a_card_that_does_not_exist_is_refused_and_nothing_is_posted() {
    let (mut kit, fake, card) = desk();

    let failure = failure_of(send(&mut kit, card + 1, "mill"));

    assert_eq!(failure.error, ErrorKind::NoSuchCard);
    assert_eq!(posts(&fake), []);
}

/// `WEAVE-send-intent`: a weave the registry does not hold is refused.
#[test]
fn weave_send_intent_a_weave_the_registry_does_not_hold_is_refused_and_nothing_is_posted() {
    let (mut kit, fake, card) = desk();

    let failure = failure_of(send(&mut kit, card, "kiln"));

    assert_eq!(failure.error, ErrorKind::Refused);
    assert!(failure.text.contains("kiln"), "{}", failure.text);
    assert_eq!(posts(&fake), []);
}

/// `WEAVE-send-intent`: a card whose assignment waits is refused.
#[test]
fn weave_send_intent_a_card_that_waits_is_refused_and_nothing_is_posted() {
    let (mut kit, fake, card) = desk();
    enter_a_wait(&kit, card);

    let failure = failure_of(send(&mut kit, card, "mill"));

    assert_eq!(failure.error, ErrorKind::Refused);
    assert_eq!(posts(&fake), []);
}

/// `WEAVE-send-intent`: a card whose character is at work is refused.
#[test]
fn weave_send_intent_a_card_whose_character_is_at_work_is_refused_and_nothing_is_posted() {
    let (mut kit, fake, _card) = desk_over(kit_up());
    let busy = kit.new_card("email bob", DoerChoice::Character, &[]);

    let failure = failure_of(send(&mut kit, busy, "mill"));

    assert_eq!(failure.error, ErrorKind::Refused);
    assert_eq!(posts(&fake), []);
}

/// `WEAVE-send-intent`: the intent belongs to its card's strand.
#[test]
fn weave_send_intent_belongs_to_its_cards_strand() {
    let event = Event::Intent(Intent::SendToWeave {
        card: 9,
        weave: String::from("mill"),
    });

    assert_eq!(event.card(), Some(9));
}

/// `WEAVE-send-intent`: the door reads the intent.
#[test]
fn weave_send_intent_the_door_reads_the_intent() {
    let read = parse_intent(br#"{"kind":"send-to-weave","card":4,"weave":"mill"}"#);

    assert_eq!(
        read,
        Ok(Intent::SendToWeave {
            card: 4,
            weave: String::from("mill"),
        })
    );
}

/// `WEAVE-send-intent`: the door refuses a weave's id that is empty or over
/// its size.
#[rstest]
#[case(String::new())]
#[case("m".repeat(201))]
fn weave_send_intent_the_door_refuses_a_weaves_id_out_of_its_size(#[case] weave: String) {
    let intent = serde_json::json!({ "kind": "send-to-weave", "card": 4, "weave": weave });

    let read = parse_intent(intent.to_string().as_bytes());

    assert_eq!(
        read.map_err(|failed| failed.error),
        Err(ErrorKind::BadIntent)
    );
}
