// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card's wait on a weave's record is told apart from a wait on a
//! folder's gate (`specs/11-weaves.md`, `WEAVE-wait`, `WEAVE-rest-not-done`):
//! both are `Work` waits, and only the gate's wait lands by a merge and
//! takes the outside's facts.
//!
//! The weave's states have made-up names (`WEAVE-no-names`).

mod common;

use common::Kit;
use thread_flow_ports::folder::{OutsideEvent, OutsideKind};
use thread_flow_protocol::{Action, DoerChoice, Intent, StateName, View, WaitName};
use thread_flow_service::core::Event;
use thread_flow_service::weave_reading::Rest;
use thread_flow_service::weaves::{RecordRead, Rested, Seen};
use thread_flow_testkit::weave::FakeWeave;

/// A weave of two made-up states.
const WRITTEN: &[u8] = br#"{"weavecode":0.1,"start":"heddle","state":{"heddle":{"move":[{"completed":"selvage"}]},"selvage":{"rests":"returned"}}}"#;

/// A core over a fake running weave added as `loom`, whose one card, the
/// person's own, was sent to it and waits on the record.
fn waiting_on_a_record() -> (Kit, FakeWeave, u64) {
    let mut kit = common::kit();
    let fake = FakeWeave::following(WRITTEN);
    kit.core.set_weave(Box::new(fake.clone()));
    kit.intent(common::add_weave("loom", "http://127.0.0.1:7766", None));
    let card = kit.new_card("wind the warp", DoerChoice::Person, &[]);
    kit.intent(Intent::SendToWeave {
        card,
        weave: String::from("loom"),
    });
    (kit, fake, card)
}

/// The same desk, once the record came back and the card waits on the
/// person's answer.
fn asking_about_a_record() -> (Kit, FakeWeave, u64) {
    let (mut kit, fake, card) = waiting_on_a_record();
    kit.core.handle(Event::Record(RecordRead {
        card,
        weave: String::from("loom"),
        record: fake.held().remove(0).id,
        seen: Seen::Resting(Rested {
            state: String::from("selvage"),
            rest: Some(Rest::Returned),
            why: None,
            fields: thread_flow_ports::weave::Fields::new(),
        }),
    }));
    (kit, fake, card)
}

/// The person promises the card and reports it done, so its state allows
/// an accept.
fn report_done(kit: &mut Kit, card: u64) {
    kit.intent(Intent::Move {
        card,
        action: Action::Promise,
    });
    kit.intent(Intent::Report {
        card,
        result: String::from("wound, forty ends"),
    });
}

fn accept(kit: &mut Kit, card: u64) -> Vec<View> {
    kit.intent(Intent::Move {
        card,
        action: Action::Accept,
    })
}

fn a_gate_passed() -> Event {
    Event::Outside(OutsideEvent::new(
        "repo",
        "gate-9",
        OutsideKind::GatePassed {
            sha: String::from("0123abc"),
            entry: String::from("ok"),
        },
    ))
}

/// `WEAVE-rest-not-done`, `TASK-moves`: the accept of a card that waits on a
/// weave's record is the person's move alone: it reads no gate and merges
/// nothing, so a card reported done is accepted.
#[test]
fn weave_rest_not_done_a_card_that_waits_on_a_record_is_accepted_without_a_gate() {
    let (mut kit, _fake, card) = waiting_on_a_record();
    report_done(&mut kit, card);

    let views = accept(&mut kit, card);

    assert_eq!(common::failure(&views), None);
    assert_eq!(kit.card(card).state, StateName::Accepted);
}

/// `WEAVE-rest-not-done`: the accept leaves the card's wait on the record as
/// it is: the record is still read until it rests.
#[test]
fn weave_rest_not_done_an_accept_leaves_the_wait_on_the_record() {
    let (mut kit, _fake, card) = waiting_on_a_record();
    report_done(&mut kit, card);

    accept(&mut kit, card);

    let waits: Vec<u64> = kit
        .core
        .weave_waits()
        .into_iter()
        .map(|wait| wait.card)
        .collect();
    assert_eq!(
        kit.card(card).wait.map(|wait| wait.on),
        Some(WaitName::Work)
    );
    assert_eq!(waits, [card]);
}

/// `WEAVE-rest-not-done`, `TASK-moves`: a card that waits on a record and is
/// not reported done is refused by the move's own check, and not for a gate
/// or a folder it never had.
#[test]
fn weave_rest_not_done_an_accept_the_state_does_not_allow_is_the_moves_own_refusal() {
    let (mut kit, _fake, card) = waiting_on_a_record();

    let views = accept(&mut kit, card);

    let text = common::failure(&views).map(|failed| failed.text.clone());
    assert_eq!(
        text.as_deref(),
        Some("the card does not allow that move now")
    );
}

/// `WEAVE-wait`, `OUT-view`: an outside fact is not about a card for the
/// reason alone that the card waits on a weave's record: the card shows no
/// last outside event.
#[test]
fn weave_wait_an_outside_fact_is_not_recorded_on_a_card_that_waits_on_a_record() {
    let (mut kit, _fake, card) = waiting_on_a_record();

    kit.core.handle(a_gate_passed());

    assert_eq!(kit.card(card).last_event, None);
}

/// `WEAVE-rest-returned`, `OUT-view`: nor is it about a card that waits on
/// the person's answer to a record that came back.
#[test]
fn weave_wait_an_outside_fact_is_not_recorded_on_a_card_that_asks_about_a_record() {
    let (mut kit, _fake, card) = asking_about_a_record();

    kit.core.handle(a_gate_passed());

    assert_eq!(kit.card(card).last_event, None);
}

/// `OUT-wake`, `WEAVE-wait`: an outside fact leaves a card that waits on a
/// record waiting on it.
#[test]
fn weave_wait_an_outside_fact_leaves_the_wait_on_the_record() {
    let (mut kit, _fake, card) = waiting_on_a_record();
    let before = kit.store.changes();

    kit.core.handle(a_gate_passed());

    assert_eq!(kit.store.changes(), before);
    assert_eq!(
        kit.card(card).wait.map(|wait| wait.on),
        Some(WaitName::Work)
    );
}
