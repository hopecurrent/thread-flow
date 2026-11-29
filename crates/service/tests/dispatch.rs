// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Dispatch: filling nobody, leaving a named doer alone, and blocking a card
//! no candidate can do (`DSP-*` in `specs/06-resources.md`).

mod common;

use thread_flow_domain::commitment::{Move, Party};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::{Doer, Needs};
use thread_flow_ports::{DoerId, DoerInfo, Store};
use thread_flow_protocol::{View, ViewRef, Who};
use thread_flow_service::dispatch;
use thread_flow_service::fakes::FakeDoers;

fn character(name: &str, caps: &[&str], cost: f64) -> DoerInfo {
    DoerInfo {
        who: DoerId::Character {
            name: name.to_owned(),
            model: format!("{name}-model"),
        },
        capabilities: caps.iter().map(|cap| (*cap).to_owned()).collect(),
        meets_every_need: false,
        free_now: true,
        cost,
    }
}

fn roster(kit: &mut common::Kit) -> thread_flow_protocol::RosterView {
    match kit.show(ViewRef::Roster).into_iter().next() {
        Some(View::Roster(view)) => view,
        other => panic!("the roster shows as a roster, not {other:?}"),
    }
}

#[test]
fn a_card_with_nobody_gains_a_doer_and_its_assignment_holds_the_reason() {
    let doers = FakeDoers::new(vec![character("helper", &["write text"], 1.0)]);
    let mut kit = common::kit_with_doers(common::settings(), vec![Box::new(doers)]);
    kit.store
        .append(&common::added("book the hall", Doer::Nobody))
        .expect("the store keeps the card");
    let view = roster(&mut kit);
    assert_eq!(view.cards.len(), 1);
    assert_eq!(
        view.cards[0].doer,
        Who::Character {
            name: String::from("helper"),
        }
    );
    assert!(view.last.is_some());
    let Some(Change::Assign { rule, .. }) = kit
        .store
        .changes()
        .into_iter()
        .find(|change| matches!(change, Change::Assign { .. }))
    else {
        panic!("the assignment was written");
    };
    assert!(rule.as_str().starts_with("capability-first"));
}

#[test]
fn a_round_gives_two_cards_to_two_free_doers_in_card_order() {
    let doers = FakeDoers::new(vec![
        character("alpha", &["write text"], 1.0),
        character("beta", &["write text"], 1.0),
        character("coder", &["write code"], 1.0),
    ]);
    let mut kit = common::kit_with_doers(common::settings(), vec![Box::new(doers)]);
    kit.store
        .append(&common::added("write one", Doer::Nobody))
        .expect("the store keeps the first card");
    kit.store
        .append(&common::added("write two", Doer::Nobody))
        .expect("the store keeps the second card");
    let view = roster(&mut kit);
    assert_eq!(
        view.cards[0].doer,
        Who::Character {
            name: String::from("alpha"),
        }
    );
    assert_eq!(
        view.cards[1].doer,
        Who::Character {
            name: String::from("beta"),
        },
        "the second card sees the first card's load"
    );
}

#[test]
fn a_card_no_candidate_can_do_is_blocked_once_with_the_unmet_need_named() {
    let doers = FakeDoers::new(vec![character("helper", &["write text"], 1.0)]);
    let mut kit = common::kit_with_doers(common::settings(), vec![Box::new(doers)]);
    let card = TaskId::numbered(0);
    kit.store
        .append(&common::added("climb the hill", Doer::Nobody))
        .expect("the store keeps the card");
    kit.store
        .append(&common::by(
            Writer::Person,
            Change::Needs {
                task: card,
                needs: Needs::new(vec![String::from("is at the hill")]).expect("one need"),
            },
        ))
        .expect("the store keeps the need");
    let first = roster(&mut kit);
    assert!(first.cards.is_empty());
    assert_eq!(first.blocked.len(), 1);
    assert!(first.blocked[0].reason.contains("is at the hill"));
    let block = kit
        .store
        .changes()
        .into_iter()
        .filter(|change| matches!(change, Change::Block { .. }))
        .count();
    assert_eq!(block, 1);
    let again = roster(&mut kit);
    assert_eq!(again.blocked, first.blocked);
    let block = kit
        .store
        .changes()
        .into_iter()
        .filter(|change| matches!(change, Change::Block { .. }))
        .count();
    assert_eq!(block, 1, "a second round writes no second block");
}

#[test]
fn dispatch_reads_the_blocked_assignment_and_its_rule() {
    let doers = FakeDoers::new(vec![character("helper", &["write text"], 1.0)]);
    let mut kit = common::kit_with_doers(common::settings(), vec![Box::new(doers)]);
    kit.store
        .append(&common::added("climb the hill", Doer::Nobody))
        .expect("the store keeps the card");
    kit.store
        .append(&common::by(
            Writer::Person,
            Change::Needs {
                task: TaskId::numbered(0),
                needs: Needs::new(vec![String::from("is at the hill")]).expect("one need"),
            },
        ))
        .expect("the store keeps the need");
    let _ = roster(&mut kit);
    let board = thread_flow_service::cards::load(&kit.store).expect("the board");
    let blocked = dispatch::blocked(&board);
    assert_eq!(blocked.len(), 1);
    assert_eq!(
        blocked[0].state(),
        thread_flow_domain::assignment::AssignmentState::Blocked
    );
    assert!(blocked[0].rule().as_str().starts_with("capability-first"));
}

#[test]
fn a_card_naming_a_doer_is_byte_identical_after_each_hand_over_state() {
    let card = TaskId::numbered(0);
    let named = Doer::Character {
        model: String::from("named"),
    };
    let promise = common::by(
        Writer::Character(String::from("named")),
        Change::Make {
            task: card,
            by: Party::Performer,
            mv: Move::Promise,
        },
    );
    let decline = common::by(
        Writer::Character(String::from("named")),
        Change::Make {
            task: card,
            by: Party::Performer,
            mv: Move::Decline,
        },
    );
    let release = common::by(
        Writer::Character(String::from("named")),
        Change::Make {
            task: card,
            by: Party::Performer,
            mv: Move::Release,
        },
    );
    let lapsed = common::by(Writer::Person, Change::Lapse { task: card });
    let cases: [(&str, Vec<Entry>); 4] = [
        ("requested", vec![common::added("work", named.clone())]),
        (
            "declined",
            vec![common::added("work", named.clone()), decline],
        ),
        (
            "released",
            vec![common::added("work", named.clone()), promise, release],
        ),
        ("lapsed", vec![common::added("work", named.clone()), lapsed]),
    ];
    cases.into_iter().for_each(|(state, entries)| {
        let doers = FakeDoers::new(vec![
            character("cheaper", &["write text"], 0.0),
            character("named", &["write text"], 9.0),
        ]);
        let mut kit = common::kit_with_doers(common::settings(), vec![Box::new(doers)]);
        entries
            .iter()
            .for_each(|entry| kit.store.append(entry).expect("the store keeps it"));
        let before = kit.store.changes();
        let _ = roster(&mut kit);
        assert_eq!(kit.store.changes(), before, "{state}: no entry was written");
        let board = thread_flow_service::cards::load(&kit.store).expect("the board");
        assert_eq!(board.graph.task(card).map(|task| task.doer()), Some(&named));
    });
}
