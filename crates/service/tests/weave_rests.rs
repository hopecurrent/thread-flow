// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What a card does when the record it waits on comes to rest
//! (`specs/11-weaves.md`, section 2.6), by the kind of rest alone.
//!
//! `WEAVE-rest-test`, `WEAVE-no-names`: the weave's states have made-up
//! names that appear nowhere in Thread Flow's code, and each read is handed
//! to the core as the server's asking loop would hand it.

mod common;

use common::Kit;
use rstest::rstest;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_domain::assignment::{AssignmentLedger, AssignmentState, WaitOn};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_ports::weave::{Fields, Reason};
use thread_flow_protocol::{
    ATTN_WAIT_ENDED, DoerChoice, Intent, Part, RestName, StateName, View, WEAVE_FIELDS, WaitName,
    WeaveFieldView, WeaveRecordView,
};
use thread_flow_service::core::{Event, Settings};
use thread_flow_service::resources::Registry;
use thread_flow_service::weave_reading::Rest;
use thread_flow_service::weaves::{
    ANSWER, ANSWERED, OWNER, RecordRead, Rested, Seen, Sent, answer_patch, fields_as_text,
    returned, wait_name, wait_on_owner,
};
use thread_flow_testkit::weave::{Call, FakeWeave};

/// A weave of made-up states: one a record moves through, one for each kind
/// of rest, and one that says no `rests` and has no way out.
const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "start": "quillon",
  "state": {
    "quillon": { "move": [{ "completed": "fuller" }] },
    "fuller": { "why": "The edge is not true.", "rests": "returned" },
    "tang": { "why": "The blade holds an edge.", "rests": "finished" },
    "ricasso": { "why": "The steel cracked.", "rests": "failed" },
    "pommel": { "why": "It goes to the polisher.", "rests": "forwarded" },
    "choil": {}
  }
}"#;

const WHY: &str = "The edge is not true.";

fn fields_of(pairs: &[(&str, Value)]) -> Fields {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}

/// The fields the resting record holds in these tests.
fn held() -> Fields {
    fields_of(&[
        ("burr", json!("on the left side")),
        ("passes", json!(3)),
        ("statement", json!("grind the blade")),
    ])
}

fn field(name: &str, text: &str) -> WeaveFieldView {
    WeaveFieldView {
        name: name.to_owned(),
        text: text.to_owned(),
    }
}

fn at_rest(state: &str, rest: Option<Rest>, why: Option<&str>) -> Seen {
    Seen::Resting(Rested {
        state: state.to_owned(),
        rest,
        why: why.map(str::to_owned),
        fields: held(),
    })
}

fn came_back() -> Seen {
    at_rest("fuller", Some(Rest::Returned), Some(WHY))
}

/// A core over a fake running weave added as `anvil`, whose one card was
/// sent to it and waits on the record.
fn sent_card() -> (Kit, FakeWeave, u64) {
    sent_card_with(common::settings())
}

/// The fake running weave, added to `kit` under the id `anvil`.
fn anvil(kit: &mut Kit) -> FakeWeave {
    let fake = FakeWeave::following(WRITTEN);
    kit.core.set_weave(Box::new(fake.clone()));
    kit.intent(common::add_weave("anvil", "http://127.0.0.1:7755", None));
    fake
}

fn sent_card_with(settings: Settings) -> (Kit, FakeWeave, u64) {
    let mut kit = common::kit_with(settings);
    let fake = anvil(&mut kit);
    let card = kit.new_card("grind the blade", DoerChoice::Person, &[]);
    kit.intent(Intent::SendToWeave {
        card,
        weave: String::from("anvil"),
    });
    (kit, fake, card)
}

fn the_record(fake: &FakeWeave) -> String {
    fake.held().remove(0).id
}

/// Tells the core what a read of the card's record showed.
fn read_shows(kit: &mut Kit, fake: &FakeWeave, card: u64, seen: Seen) -> Vec<View> {
    kit.core.handle(Event::Record(RecordRead {
        card,
        weave: String::from("anvil"),
        record: the_record(fake),
        seen,
    }))
}

/// A desk whose card's record was read at rest as `seen`.
fn rested_as(seen: Seen) -> (Kit, FakeWeave, u64) {
    let (mut kit, fake, card) = sent_card();
    read_shows(&mut kit, &fake, card, seen);
    (kit, fake, card)
}

fn record_of(kit: &mut Kit, card: u64) -> WeaveRecordView {
    kit.card(card).weave.expect("the card's record")
}

fn waits(card: u64, on: WaitOn) -> Entry {
    common::by(
        Writer::Person,
        Change::Wait {
            card: TaskId::numbered(card),
            on,
            deadline: None,
            next_check: Some(std::time::Duration::from_secs(60)),
        },
    )
}

fn woke(card: u64) -> Entry {
    common::by(
        Writer::Person,
        Change::Wake {
            card: TaskId::numbered(card),
            to: thread_flow_domain::assignment::WakeTo::Running,
        },
    )
}

fn on_work(run: &str) -> WaitOn {
    WaitOn::Work {
        run: run.to_owned(),
    }
}

fn on_person(who: &str) -> WaitOn {
    WaitOn::Person {
        who: who.to_owned(),
    }
}

/// `WEAVE-rest-returned`: a record that rests as returned makes the card's
/// wait a `Person` wait on the owner.
#[test]
fn weave_rest_returned_the_cards_wait_becomes_a_person_wait_on_the_owner() {
    let (mut kit, _fake, card) = rested_as(came_back());

    let wait = kit.card(card).wait.expect("the wait");

    assert_eq!((wait.on, wait.what.as_str()), (WaitName::Person, OWNER));
}

/// `WEAVE-rest-returned`: the card is in the attention set, as a wait on a
/// person is (`ATTN-wait-ended`).
#[test]
fn weave_rest_returned_the_card_is_in_the_attention_set() {
    let (mut kit, _fake, card) = rested_as(came_back());

    let rows = kit.card(card).attention.rows;

    let named: Vec<(u64, &str)> = rows.iter().map(|row| (row.card, &*row.rule)).collect();
    assert_eq!(named, [(card, ATTN_WAIT_ENDED)]);
}

/// `WEAVE-rest-returned`, `WEAVE-shown-as-text`: the card's view shows the
/// state's `why` and the record's fields as the reasons, each as text.
#[test]
fn weave_rest_returned_the_view_shows_the_why_and_the_fields_as_the_reasons() {
    let (mut kit, fake, card) = rested_as(came_back());

    let shown = record_of(&mut kit, card);

    assert_eq!(
        shown,
        WeaveRecordView {
            weave: String::from("anvil"),
            record: the_record(&fake),
            state: Some(String::from("fuller")),
            why: Some(String::from(WHY)),
            asks: true,
            rested: true,
            rest: Some(RestName::Returned),
            fields: vec![
                field("burr", "on the left side"),
                field("passes", "3"),
                field("statement", "grind the blade"),
            ],
            ..WeaveRecordView::default()
        }
    );
}

/// `WEAVE-rest-returned`: the server stops reading the record while the
/// card waits on the person: the core names no card that waits on a record.
#[test]
fn weave_rest_returned_no_record_is_read_while_the_card_waits_on_the_person() {
    let (mut kit, _fake, _card) = rested_as(came_back());

    let waits = kit.core.weave_waits();

    assert_eq!(waits, Vec::new());
}

/// `WEAVE-rest-returned`: the screens are told that the card changed.
#[test]
fn weave_rest_returned_the_screens_are_told() {
    let (mut kit, fake, card) = sent_card();

    let views = read_shows(&mut kit, &fake, card, came_back());

    assert_eq!(views, [View::Changed]);
}

/// `WEAVE-rest-returned`, `ASG-derived`: after a restart the card still
/// waits on the owner and still asks, from the entries alone.
#[test]
fn weave_rest_returned_after_a_restart_the_card_still_asks() {
    let (kit, fake, card) = rested_as(came_back());

    let mut again = common::reopened(common::settings(), &kit);

    assert_eq!(
        record_of(&mut again, card),
        WeaveRecordView {
            weave: String::from("anvil"),
            record: the_record(&fake),
            asks: true,
            ..WeaveRecordView::default()
        }
    );
}

/// `WEAVE-rest-returned`: a card that waits on its record does not ask.
#[test]
fn weave_rest_returned_a_card_that_waits_on_its_record_does_not_ask() {
    let (mut kit, _fake, card) = sent_card();

    let shown = record_of(&mut kit, card);

    assert!(!shown.asks);
}

/// `WEAVE-rest-returned`: the record a card asks about comes from that
/// card's own waits: a second card sent after the record came back changes
/// nothing of what the first asks.
#[test]
fn weave_rest_returned_another_cards_wait_changes_nothing_of_what_a_card_asks() {
    let (mut kit, _fake, card) = rested_as(came_back());
    let other = kit.new_card("oil the vise", DoerChoice::Person, &[]);
    kit.intent(Intent::SendToWeave {
        card: other,
        weave: String::from("anvil"),
    });

    let asks = kit.card(card).weave.map(|record| record.asks);

    assert_eq!(asks, Some(true));
}

/// `WEAVE-rest-returned`: the record a card asks about is the one its wait
/// before the wait on the owner names, and no other wait asks.
#[rstest]
#[case(&[on_work("weave anvil r1"), wait_on_owner()], Some(("anvil", "r1")))]
#[case(&[on_work("weave anvil r1"), wait_on_owner(), on_work("weave anvil r1")], None)]
#[case(&[on_work("weave anvil r1"), on_person("a reviewer")], None)]
#[case(&[on_work("cargo test"), wait_on_owner()], None)]
#[case(&[wait_on_owner()], None)]
#[case(&[], None)]
fn weave_rest_returned_the_record_asked_about_comes_from_the_entries(
    #[case] waited: &[WaitOn],
    #[case] asked: Option<(&str, &str)>,
) {
    let entries = waited_in_turn(waited);
    let ledger = AssignmentLedger::replay(&entries).expect("the ledger");

    let found = returned(&entries, &ledger, TaskId::numbered(0));

    assert_eq!(
        found,
        asked.map(|(weave, record)| Sent {
            weave: weave.to_owned(),
            record: record.to_owned(),
        })
    );
}

/// The entries of card 0, started, that entered each wait of `waited` in
/// turn and woke to running between them.
fn waited_in_turn(waited: &[WaitOn]) -> Vec<Entry> {
    let card = TaskId::numbered(0);
    let started = [
        Change::Assign {
            card,
            doer: common::character(),
            role: thread_flow_domain::assignment::Role::Doer,
            rule: thread_flow_domain::assignment::Rule::new(String::from("a test"))
                .expect("a rule"),
        },
        Change::Claim {
            card,
            to: thread_flow_domain::assignment::ClaimTo::Claimed,
        },
        Change::Claim {
            card,
            to: thread_flow_domain::assignment::ClaimTo::Running,
        },
    ];
    let mut entries = vec![common::added("grind the blade", common::character())];
    entries.extend(
        started
            .into_iter()
            .map(|change| common::by(Writer::Person, change)),
    );
    entries.extend(
        waited
            .iter()
            .flat_map(|on| [woke(0), waits(0, on.clone())])
            .skip(1),
    );
    entries
}

/// `WEAVE-rest-returned`: a wake or a wait the store refuses is a fault on
/// the card, and no entry is half kept as a wait on the person.
#[rstest]
#[case(0)]
#[case(1)]
fn weave_rest_returned_an_entry_the_store_refuses_is_a_fault(#[case] appends: usize) {
    let (mut kit, fake, card) = sent_card();
    kit.store.fail_appends_after(appends);

    read_shows(&mut kit, &fake, card, came_back());

    let (part, on, _text) = kit.faults().remove(0);
    assert_eq!((part, on), (Part::Run, Some(card)));
    assert!(!record_of(&mut kit, card).asks);
}

/// `WEAVE-shown-as-text`: a field's value that is text is shown as that
/// text, markup and all, and any other value as its JSON.
#[rstest]
#[case(json!("plain words"), "plain words")]
#[case(json!("<b>bold</b> [a link](file:///etc/passwd)"), "<b>bold</b> [a link](file:///etc/passwd)")]
#[case(json!(7), "7")]
#[case(json!(true), "true")]
#[case(json!(null), "null")]
#[case(json!(["a", 1]), r#"["a",1]"#)]
#[case(json!({"deep": "er"}), r#"{"deep":"er"}"#)]
fn weave_shown_as_text_a_fields_value_is_text(#[case] value: Value, #[case] text: &str) {
    let (shown, more) = fields_as_text(&fields_of(&[("note", value)]));

    assert_eq!((shown, more), (vec![field("note", text)], 0));
}

/// `WEAVE-shown-as-text`: a name and a value are cut to the view's sizes.
#[test]
fn weave_shown_as_text_a_long_name_and_a_long_value_are_cut() {
    let long = fields_of(&[(&"n".repeat(300), json!("v".repeat(3_000)))]);

    let (shown, _more) = fields_as_text(&long);

    assert_eq!(shown, [field(&"n".repeat(200), &"v".repeat(1_000))]);
}

/// `WEAVE-shown-as-text`: a view holds a bounded number of fields and counts
/// the rest.
#[test]
fn weave_shown_as_text_fields_past_the_most_are_counted() {
    let many: Fields = (0..WEAVE_FIELDS + 4)
        .map(|n| (format!("field-{n:03}"), json!(n)))
        .collect();

    let (shown, more) = fields_as_text(&many);

    assert_eq!((shown.len(), more), (WEAVE_FIELDS, 4));
}

const SAID: &str = "true it on the coarse stone first";

/// The person's answer to what the card asks, under the request key `key`.
fn answer(kit: &mut Kit, card: u64, key: &str) -> Vec<View> {
    kit.intent(Intent::Answer {
        card,
        text: String::from(SAID),
        request: key.to_owned(),
    })
}

/// A desk whose card's record came back and whose person answered.
fn answered() -> (Kit, FakeWeave, u64) {
    let (mut kit, fake, card) = rested_as(came_back());
    answer(&mut kit, card, "key-1");
    (kit, fake, card)
}

/// A desk whose card's record came back, and whose person's answer went as
/// a patch that failed as `reason`.
fn answer_failed(reason: Reason) -> (Kit, FakeWeave, u64) {
    let (mut kit, fake, card) = rested_as(came_back());
    fake.trouble(reason);
    answer(&mut kit, card, "key-1");
    (kit, fake, card)
}

fn patches(fake: &FakeWeave) -> Vec<Call> {
    fake.calls()
        .into_iter()
        .filter(|call| matches!(call, Call::Patch { .. }))
        .collect()
}

fn posts(fake: &FakeWeave) -> usize {
    fake.calls()
        .iter()
        .filter(|call| matches!(call, Call::Post(_)))
        .count()
}

/// `WEAVE-answer`: the patch sets the person's answer as text under one
/// fixed name, and `true` under a second, and nothing else.
#[test]
fn weave_answer_the_patch_holds_the_answer_as_text_and_that_one_was_given() {
    let patch = answer_patch(SAID);

    assert_eq!(
        patch,
        fields_of(&[("answer", json!(SAID)), ("answered", json!(true))])
    );
    assert_eq!((ANSWER, ANSWERED), ("answer", "answered"));
}

/// `WEAVE-answer`: the person's answer goes to the running weave as exactly
/// one patch of the record that came back.
#[test]
fn weave_answer_the_answer_goes_as_exactly_one_patch_of_that_record() {
    let (_kit, fake, _card) = answered();

    assert_eq!(
        patches(&fake),
        [Call::Patch {
            id: the_record(&fake),
            patch: answer_patch(SAID),
        }]
    );
}

/// `WEAVE-answer`: no second record is posted for an answer.
#[test]
fn weave_answer_no_second_record_is_posted() {
    let (_kit, fake, _card) = answered();

    assert_eq!((posts(&fake), fake.held().len()), (1, 1));
}

/// `WEAVE-answer`: after a patch that answers, the card's wait is a `Work`
/// wait on the same record again.
#[test]
fn weave_answer_the_card_waits_on_the_same_record_again() {
    let (mut kit, fake, card) = answered();

    let wait = kit.card(card).wait.expect("the wait");

    let record = Sent {
        weave: String::from("anvil"),
        record: the_record(&fake),
    };
    assert_eq!((wait.on, wait.what), (WaitName::Work, wait_name(&record)));
}

/// `WEAVE-answer`, `WEAVE-ask-backoff`: reading starts again: the card is
/// named to the asking loop, in a wait entered when the patch was sent, with
/// a next check of two seconds.
#[test]
fn weave_answer_reading_starts_again_at_two_seconds() {
    let (mut kit, _fake, card) = rested_as(came_back());
    kit.clock.tick(std::time::Duration::from_secs(90));
    let sent_at = thread_flow_ports::Clock::now(kit.clock.as_ref());

    answer(&mut kit, card, "key-1");

    let waiting: Vec<(u64, std::time::SystemTime)> = kit
        .core
        .weave_waits()
        .into_iter()
        .map(|wait| (wait.card, wait.since))
        .collect();
    let next = AssignmentLedger::replay(&kit.store.appended())
        .expect("the ledger")
        .wait(TaskId::numbered(card))
        .and_then(thread_flow_domain::assignment::Wait::next_check);
    assert_eq!(waiting, [(card, sent_at)]);
    assert_eq!(next, Some(std::time::Duration::from_secs(2)));
}

/// `WEAVE-answer`: once answered, the card no longer asks, no wait of its
/// own wants the person, and its view no longer holds the record's fields.
#[test]
fn weave_answer_the_card_no_longer_asks() {
    let (mut kit, fake, card) = answered();

    let view = kit.card(card);

    let rules: Vec<&str> = view.attention.rows.iter().map(|row| &*row.rule).collect();
    assert!(!rules.contains(&ATTN_WAIT_ENDED), "{rules:?}");
    assert_eq!(
        view.weave,
        Some(WeaveRecordView {
            weave: String::from("anvil"),
            record: the_record(&fake),
            state: Some(String::from("fuller")),
            why: Some(String::from(WHY)),
            waits: true,
            ..WeaveRecordView::default()
        })
    );
}

/// `WEAVE-answer`: the same answer sent twice under one request key is one
/// patch.
#[test]
fn weave_answer_an_answer_sent_twice_under_one_key_is_one_patch() {
    let (mut kit, fake, card) = answered();

    answer(&mut kit, card, "key-1");

    assert_eq!(patches(&fake).len(), 1);
}

/// `WEAVE-answer`: after a restart the entries still say which record the
/// answer goes to.
#[test]
fn weave_answer_after_a_restart_the_answer_still_goes_to_the_record() {
    let (kit, before, card) = rested_as(came_back());
    let mut again = common::reopened(common::settings(), &kit);
    let fake = anvil(&mut again);

    answer(&mut again, card, "key-1");

    assert_eq!(
        patches(&fake),
        [Call::Patch {
            id: the_record(&before),
            patch: answer_patch(SAID),
        }]
    );
}

/// `WEAVE-answer-failed`: a patch that fails leaves the card waiting on the
/// person, keeps the answer in the card's view, and shows the reason: busy
/// while a command runs, unreachable, and refused.
#[rstest]
#[case(Reason::Busy)]
#[case(Reason::Unreachable)]
#[case(Reason::Refused)]
#[case(Reason::TimedOut)]
fn weave_answer_failed_the_card_keeps_asking_with_the_answer_and_the_reason(
    #[case] reason: Reason,
) {
    let (mut kit, _fake, card) = answer_failed(reason);

    let view = kit.card(card);

    let shown = view.weave.expect("the record");
    let trouble = shown.trouble.unwrap_or_default();
    assert_eq!(view.wait.map(|wait| wait.on), Some(WaitName::Person));
    assert_eq!((shown.asks, shown.answer.as_deref()), (true, Some(SAID)));
    assert!(trouble.starts_with(reason.word()), "{trouble}");
}

/// `WEAVE-answer-failed`: a patch of a record whose state's command is
/// running fails as busy, as the running weave answers it.
#[test]
fn weave_answer_failed_a_patch_while_a_command_runs_shows_busy() {
    let (mut kit, fake, card) = rested_as(came_back());
    fake.set_busy(&the_record(&fake), true);

    answer(&mut kit, card, "key-1");

    let trouble = record_of(&mut kit, card).trouble.unwrap_or_default();
    assert!(trouble.starts_with(Reason::Busy.word()), "{trouble}");
}

/// `WEAVE-answer-failed`: a patch that fails writes no entry, and the
/// reasons stay in the view.
#[test]
fn weave_answer_failed_a_failed_patch_writes_nothing_and_keeps_the_reasons() {
    let (mut kit, fake, card) = rested_as(came_back());
    let before = kit.store.changes();
    fake.trouble(Reason::Unreachable);

    answer(&mut kit, card, "key-1");

    let shown = record_of(&mut kit, card);
    assert_eq!(kit.store.changes(), before);
    assert_eq!((shown.why.as_deref(), shown.fields.len()), (Some(WHY), 3));
}

/// `WEAVE-answer-failed`, `WEAVE-answer`: the answer sent again once the
/// weave answers goes as a patch, and the kept answer and the reason leave
/// the view.
#[test]
fn weave_answer_failed_the_answer_sent_again_goes_once_the_weave_answers() {
    let (mut kit, fake, card) = answer_failed(Reason::Unreachable);
    fake.calm();

    answer(&mut kit, card, "key-2");

    let shown = record_of(&mut kit, card);
    assert_eq!(
        (shown.asks, shown.answer, shown.trouble),
        (false, None, None)
    );
}

/// `WEAVE-answer-failed`: an answer for a record whose weave the registry no
/// longer holds fails, with the weave's id as the reason, and sends nothing.
#[test]
fn weave_answer_failed_a_weave_the_registry_does_not_hold_is_the_reason() {
    let registry = Arc::new(Mutex::new(Registry::default()));
    let (mut kit, fake, card) = sent_card_with(Settings {
        registry: Arc::clone(&registry),
        ..common::settings()
    });
    read_shows(&mut kit, &fake, card, came_back());
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove_weave(&mut kit.store.clone(), "anvil")
        .expect("the weave is removed behind the core's back");

    answer(&mut kit, card, "key-1");

    let shown = record_of(&mut kit, card);
    assert_eq!(patches(&fake), Vec::new());
    assert_eq!(
        (shown.asks, shown.trouble.as_deref()),
        (true, Some("no weave has the id anvil"))
    );
}

/// `WEAVE-answer`: a wake or a wait the store refuses after the patch is a
/// failure the person sees, and the card still asks.
#[rstest]
#[case(0)]
#[case(1)]
fn weave_answer_an_entry_the_store_refuses_is_a_failure(#[case] appends: usize) {
    let (mut kit, _fake, card) = rested_as(came_back());
    kit.store.fail_appends_after(appends);

    let views = answer(&mut kit, card, "key-1");

    assert!(common::failure(&views).is_some(), "{views:?}");
}

/// `WEAVE-remove`: a weave is not removed while a card waits on the person's
/// answer to a record that came back in it.
#[test]
fn weave_remove_is_refused_while_a_card_asks_about_a_record_in_the_weave() {
    let (mut kit, _fake, _card) = rested_as(came_back());

    let views = kit.intent(Intent::Settings {
        op: thread_flow_protocol::SettingsOp::RemoveWeave {
            id: String::from("anvil"),
        },
    });

    assert!(common::failure(&views).is_some(), "{views:?}");
}

/// `WEAVE-answer`: an answer for a card whose record has not come back is
/// refused as an answer nobody asked for, and no patch is sent.
#[test]
fn weave_answer_an_answer_nobody_asked_for_sends_no_patch() {
    let (mut kit, fake, card) = sent_card();

    let views = answer(&mut kit, card, "key-1");

    assert!(common::failure(&views).is_some(), "{views:?}");
    assert_eq!(patches(&fake), Vec::new());
}

/// The three fields of [`held`], as the view shows them.
fn held_as_text() -> Vec<WeaveFieldView> {
    vec![
        field("burr", "on the left side"),
        field("passes", "3"),
        field("statement", "grind the blade"),
    ]
}

fn assignment_of(kit: &Kit, card: u64) -> Option<AssignmentState> {
    AssignmentLedger::replay(&kit.store.appended())
        .expect("the ledger")
        .assignment(TaskId::numbered(card))
        .map(thread_flow_domain::assignment::Assignment::state)
}

/// `WEAVE-rest-finished`, `WEAVE-rest-test`: a record that rests as finished
/// wakes the assignment to `finished`.
#[test]
fn weave_rest_finished_wakes_the_assignment_to_finished() {
    let (kit, _fake, card) = rested_as(at_rest("tang", Some(Rest::Finished), None));

    assert_eq!(assignment_of(&kit, card), Some(AssignmentState::Finished));
}

/// `WEAVE-rest-finished`: the card's view shows the record's fields as the
/// result, with the state's name and its `why`.
#[test]
fn weave_rest_finished_the_view_shows_the_fields_as_the_result() {
    let why = "The blade holds an edge.";
    let (mut kit, fake, card) = rested_as(at_rest("tang", Some(Rest::Finished), Some(why)));

    let shown = record_of(&mut kit, card);

    assert_eq!(
        shown,
        WeaveRecordView {
            weave: String::from("anvil"),
            record: the_record(&fake),
            state: Some(String::from("tang")),
            why: Some(String::from(why)),
            rested: true,
            rest: Some(RestName::Finished),
            fields: held_as_text(),
            ..WeaveRecordView::default()
        }
    );
}

/// `WEAVE-rest-failed`, `WEAVE-rest-test`: a record that rests as failed
/// wakes the assignment to `failed`.
#[test]
fn weave_rest_failed_wakes_the_assignment_to_failed() {
    let (kit, _fake, card) = rested_as(at_rest("ricasso", Some(Rest::Failed), None));

    assert_eq!(assignment_of(&kit, card), Some(AssignmentState::Failed));
}

/// `WEAVE-rest-failed`: the fault is among the card's faults and holds the
/// state's name, its `why`, and the record id.
#[test]
fn weave_rest_failed_the_fault_holds_the_state_its_why_and_the_record_id() {
    let why = "The steel cracked.";
    let (mut kit, fake, card) = rested_as(at_rest("ricasso", Some(Rest::Failed), Some(why)));

    let faults = kit.faults();

    assert_eq!(
        faults,
        [(
            Part::Run,
            Some(card),
            format!(
                "the record {} failed in the weave anvil, in the state ricasso: {why}",
                the_record(&fake)
            )
        )]
    );
}

/// `WEAVE-rest-failed`: a state that says no `why` still makes a fault with
/// the state's name and the record id.
#[test]
fn weave_rest_failed_a_state_with_no_why_still_makes_the_fault() {
    let (mut kit, fake, _card) = rested_as(at_rest("ricasso", Some(Rest::Failed), None));

    let (_part, _card, text) = kit.faults().remove(0);

    assert_eq!(
        text,
        format!(
            "the record {} failed in the weave anvil, in the state ricasso",
            the_record(&fake)
        )
    );
}

/// `WEAVE-rest-failed`: the view says the record rests as failed, with what
/// it holds.
#[test]
fn weave_rest_failed_the_view_says_the_record_failed() {
    let (mut kit, _fake, card) = rested_as(at_rest("ricasso", Some(Rest::Failed), None));

    let shown = record_of(&mut kit, card);

    assert_eq!(
        (shown.rested, shown.rest, shown.fields),
        (true, Some(RestName::Failed), held_as_text())
    );
}

/// `WEAVE-rest-failed`: a wake the store refuses is a fault, and the card
/// keeps waiting on the record.
#[test]
fn weave_rest_failed_a_wake_the_store_refuses_keeps_the_card_waiting() {
    let (mut kit, fake, card) = sent_card();
    kit.store.fail_appends_after(0);

    read_shows(
        &mut kit,
        &fake,
        card,
        at_rest("ricasso", Some(Rest::Failed), None),
    );

    assert_eq!(assignment_of(&kit, card), Some(AssignmentState::Waiting));
}

/// `WEAVE-rest-forwarded`, `WEAVE-rest-test`: a record that rests as
/// forwarded wakes the assignment to `finished`.
#[test]
fn weave_rest_forwarded_wakes_the_assignment_to_finished() {
    let (kit, _fake, card) = rested_as(at_rest("pommel", Some(Rest::Forwarded), None));

    assert_eq!(assignment_of(&kit, card), Some(AssignmentState::Finished));
}

/// `WEAVE-rest-forwarded`: the card's view says that the weave forwarded the
/// record, with the state's name and its `why`.
#[test]
fn weave_rest_forwarded_the_view_says_the_weave_forwarded_the_record() {
    let why = "It goes to the polisher.";
    let (mut kit, _fake, card) = rested_as(at_rest("pommel", Some(Rest::Forwarded), Some(why)));

    let shown = record_of(&mut kit, card);

    assert_eq!(
        (shown.rest, shown.state.as_deref(), shown.why.as_deref()),
        (Some(RestName::Forwarded), Some("pommel"), Some(why))
    );
}

/// `WEAVE-rest-forwarded`: the service posts the record nowhere by itself:
/// the running weave gets no call when a record rests as forwarded.
#[test]
fn weave_rest_forwarded_the_record_is_posted_nowhere() {
    let (mut kit, fake, card) = sent_card();
    let before = fake.calls();

    read_shows(
        &mut kit,
        &fake,
        card,
        at_rest("pommel", Some(Rest::Forwarded), None),
    );

    assert_eq!(fake.calls(), before);
}

/// `WEAVE-rest-not-done`: no kind of rest moves the card to `accepted`: it
/// stays in the state it was sent in, with the moves it had.
#[rstest]
#[case("tang", Some(Rest::Finished))]
#[case("ricasso", Some(Rest::Failed))]
#[case("fuller", Some(Rest::Returned))]
#[case("pommel", Some(Rest::Forwarded))]
#[case("choil", None)]
fn weave_rest_not_done_a_record_at_rest_does_not_accept_the_card(
    #[case] state: &str,
    #[case] rest: Option<Rest>,
) {
    let (mut kit, fake, card) = sent_card();
    let before = kit.card(card);

    read_shows(&mut kit, &fake, card, at_rest(state, rest, None));

    let after = kit.card(card);
    assert_eq!(
        (after.state, after.result, after.actions),
        (StateName::Requested, None, before.actions)
    );
}

/// `WEAVE-rest-none`, `WEAVE-rest-test`: a record in a resting state that
/// says no `rests` wakes the assignment to `finished`.
#[test]
fn weave_rest_none_wakes_the_assignment_to_finished() {
    let (kit, _fake, card) = rested_as(at_rest("choil", None, None));

    assert_eq!(assignment_of(&kit, card), Some(AssignmentState::Finished));
}

/// `WEAVE-rest-none`: the card's view shows the state's name and the
/// record's fields as they are, and no kind of rest.
#[test]
fn weave_rest_none_the_view_shows_the_states_name_and_the_fields_as_they_are() {
    let (mut kit, fake, card) = rested_as(at_rest("choil", None, None));

    let shown = record_of(&mut kit, card);

    assert_eq!(
        shown,
        WeaveRecordView {
            weave: String::from("anvil"),
            record: the_record(&fake),
            state: Some(String::from("choil")),
            rested: true,
            fields: held_as_text(),
            ..WeaveRecordView::default()
        }
    );
}

/// `WEAVE-rest-none`: nothing is sent to the running weave, and no fault is
/// made, for a record that rests with no kind of rest.
#[test]
fn weave_rest_none_sends_nothing_and_makes_no_fault() {
    let (mut kit, fake, card) = sent_card();
    let before = fake.calls();

    read_shows(&mut kit, &fake, card, at_rest("choil", None, None));

    assert_eq!((fake.calls(), kit.faults()), (before, Vec::new()));
}
