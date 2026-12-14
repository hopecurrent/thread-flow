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
use thread_flow_domain::assignment::{AssignmentLedger, WaitOn};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_ports::weave::Fields;
use thread_flow_protocol::{
    ATTN_WAIT_ENDED, DoerChoice, Intent, Part, View, WEAVE_FIELDS, WaitName, WeaveFieldView,
    WeaveRecordView,
};
use thread_flow_service::core::Event;
use thread_flow_service::weave_reading::Rest;
use thread_flow_service::weaves::{
    OWNER, RecordRead, Rested, Seen, Sent, fields_as_text, returned, wait_on_owner,
};
use thread_flow_testkit::weave::FakeWeave;

/// A weave of made-up states: one a record moves through, and one that says
/// a record resting there came back.
const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "start": "quillon",
  "state": {
    "quillon": { "move": [{ "completed": "fuller" }] },
    "fuller": { "why": "The edge is not true.", "rests": "returned" }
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
    let mut kit = common::kit();
    let fake = FakeWeave::following(WRITTEN);
    kit.core.set_weave(Box::new(fake.clone()));
    kit.intent(common::add_weave("anvil", "http://127.0.0.1:7755", None));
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
