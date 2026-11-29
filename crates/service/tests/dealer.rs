// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The dealer (`src/dealer.rs`): the ledger's order, the legal move, the wait,
//! and the one sentence a model may add without changing any of it
//! (`DEAL-*` in `specs/03-service.md`).

mod common;

use common::{Kit, added, at, character, kit_over, moved, promised, settings};
use std::time::{Duration, SystemTime};
use thread_flow_domain::assignment::{ClaimTo, Role, Rule, WaitOn};
use thread_flow_domain::commitment::{Move, Party};
use thread_flow_domain::derived::by_priority;
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::Doer;
use thread_flow_protocol::{
    ATTN_ACCEPT, ATTN_ANSWER, ATTN_BLOCKED, ATTN_COUNTER, ATTN_WAIT_ENDED, Action, AdviceRow,
    AdviceTie, AdviceView, Intent, View,
};
use thread_flow_service::cards::{self, actions};
use thread_flow_service::core::Settings;
use thread_flow_service::dealer;
use thread_flow_service::runs::explain_id;

fn advice(kit: &mut Kit) -> AdviceView {
    match kit.intent(Intent::Advise).into_iter().next() {
        Some(View::Advice(view)) => view,
        other => panic!("the advice, not {other:?}"),
    }
}

fn row_of(view: &AdviceView, card: u64) -> &AdviceRow {
    view.rows
        .iter()
        .find(|row| row.card == card)
        .expect("the card is in the advice")
}

/// A card whose assignment waits on a person.
fn waiting_on_a_person(card: u64) -> Vec<Entry> {
    let id = TaskId::numbered(card);
    let at = |place: u64| at() + Duration::from_secs(place);
    vec![
        Entry {
            writer: Writer::Person,
            at: at(1),
            change: Change::Assign {
                card: id,
                doer: character(),
                role: Role::Doer,
                rule: Rule::new(String::from("the card's own doer")).expect("a short rule"),
            },
        },
        Entry {
            writer: Writer::Person,
            at: at(2),
            change: Change::Claim {
                card: id,
                to: ClaimTo::Claimed,
            },
        },
        Entry {
            writer: Writer::Person,
            at: at(3),
            change: Change::Claim {
                card: id,
                to: ClaimTo::Running,
            },
        },
        Entry {
            writer: Writer::Person,
            at: at(4),
            change: Change::Wait {
                card: id,
                on: WaitOn::Person {
                    who: String::from("ada@example.invalid"),
                },
                deadline: None,
                next_check: Some(Duration::from_secs(60)),
            },
        },
    ]
}

fn blocked(card: u64) -> Entry {
    Entry {
        writer: Writer::Person,
        at: at(),
        change: Change::Block {
            card: TaskId::numbered(card),
            rule: Rule::new(String::from("DSP-blocked: no doer is known")).expect("a short rule"),
        },
    }
}

/// Three cards: the person's own answer, a card that waits on a person, and a
/// card nothing can do.
fn three_states() -> Kit {
    let mut entries = vec![
        added("call the venue", Doer::Person),
        added("book the room", character()),
        promised(1),
    ];
    entries.extend(waiting_on_a_person(1));
    entries.push(added("nothing can do this", character()));
    entries.push(blocked(2));
    kit_over(settings(), &entries)
}

/// A row that offers no move says what the card waits on, and when it has a
/// deadline, when that deadline is (`DEAL-waits`).
#[test]
fn the_advice_names_the_one_move_and_what_the_other_two_wait_on() {
    let mut kit = three_states();
    let view = advice(&mut kit);
    assert_eq!(view.rows.len(), 3);
    assert_eq!(
        row_of(&view, 0).action,
        Some(Action::Promise),
        "the person's own card offers the legal promise"
    );
    assert_eq!(row_of(&view, 0).rule, ATTN_ANSWER);
    let waiting = row_of(&view, 1);
    assert_eq!(waiting.action, None);
    assert_eq!(waiting.rule, ATTN_WAIT_ENDED);
    assert_eq!(
        waiting.wait.as_ref().map(|wait| wait.what.as_str()),
        Some("ada@example.invalid")
    );
    let blocked = row_of(&view, 2);
    assert_eq!(blocked.action, None);
    assert_eq!(blocked.rule, ATTN_BLOCKED);
    assert!(
        blocked
            .wait
            .as_ref()
            .is_some_and(|wait| wait.what.contains("no doer"))
    );
}

#[test]
fn every_offered_move_is_one_the_card_allows_now() {
    let mut kit = three_states();
    let board = cards::load(&kit.store).expect("the board loads");
    let view = advice(&mut kit);
    for row in &view.rows {
        if let Some(action) = row.action {
            assert!(
                actions(&board, TaskId::numbered(row.card)).contains(&action),
                "card {} offered {action:?}",
                row.card
            );
        }
    }
    assert_eq!(
        row_of(&view, 0).action.map(|action| dealer::checked_action(
            &board,
            TaskId::numbered(0),
            action
        )),
        Some(Some(Action::Promise))
    );
}

#[test]
fn a_hand_written_advice_with_an_illegal_move_is_dropped() {
    let board = cards::load(&common::SharedStore::holding(&[added(
        "call the venue",
        Doer::Person,
    )]))
    .expect("the board loads");
    let row = AdviceRow {
        order: 0,
        card: 0,
        what: String::from("call the venue"),
        action: Some(Action::Release),
        rule: String::from(ATTN_ANSWER),
        wait: None,
        tie: AdviceTie { start: 0, end: 1 },
    };
    assert_eq!(dealer::keep(&board, row.clone()), None);
    assert!(dealer::from_rows(&board, vec![row]).rows.is_empty());
    let legal = AdviceRow {
        action: Some(Action::Promise),
        ..row_of(&dealer::advice(&board, SystemTime::UNIX_EPOCH), 0).clone()
    };
    assert_eq!(dealer::from_rows(&board, vec![legal]).rows.len(), 1);
}

#[test]
fn equal_cards_are_shown_as_equal_and_the_order_is_by_priority() {
    let entries = [
        added("first", Doer::Person),
        added("second", Doer::Person),
        added("third", Doer::Person),
    ];
    let mut kit = kit_over(settings(), &entries);
    let board = cards::load(&kit.store).expect("the board loads");
    let view = advice(&mut kit);
    let order: Vec<u64> = by_priority(&board.graph)
        .into_iter()
        .map(TaskId::number)
        .collect();
    for row in &view.rows {
        let place = order
            .iter()
            .position(|&number| number == row.card)
            .expect("the card is in by_priority");
        assert_eq!(row.order, place as u64);
    }
    let mut places: Vec<u64> = view.rows.iter().map(|row| row.order).collect();
    let sorted = {
        let mut sorted = places.clone();
        sorted.sort_unstable();
        sorted
    };
    assert_eq!(places, sorted, "the advice follows by_priority's order");
    places.dedup();
    assert_eq!(places.len(), view.rows.len());
    let first = row_of(&view, 0);
    let second = row_of(&view, 1);
    assert_eq!(first.tie, second.tie, "an equal pair shares one group");
    assert!(first.tie.end - first.tie.start >= 3);
}

#[test]
fn every_rule_the_advice_can_name_is_the_ledgers() {
    let entries = [
        added("call the venue", Doer::Person),
        added("book the room", character()),
        promised(1),
        common::reported(1, "room 2"),
        added("the person asked for this", character()),
        common::countered(2, "by friday"),
    ];
    let mut kit = kit_over(settings(), &entries);
    let view = advice(&mut kit);
    let rules: Vec<&str> = view.rows.iter().map(|row| row.rule.as_str()).collect();
    assert!(rules.contains(&ATTN_ANSWER), "{rules:?}");
    assert!(rules.contains(&ATTN_ACCEPT), "{rules:?}");
    assert!(rules.contains(&ATTN_COUNTER), "{rules:?}");
}

fn speaking() -> Settings {
    Settings {
        dealer_speaks: true,
        ..settings()
    }
}

#[test]
fn the_sentence_is_off_by_default_even_when_the_host_is_up() {
    let mut kit = kit_over(settings(), &[added("call the venue", Doer::Person)]);
    kit.ready();
    let view = advice(&mut kit);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.sentence, None);
    assert!(kit_runs(&kit).is_empty(), "the setting is off by default");
}

#[test]
fn with_the_host_down_the_advice_is_complete_and_no_model_is_called() {
    let mut kit = kit_over(speaking(), &[added("call the venue", Doer::Person)]);
    let view = advice(&mut kit);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.sentence, None);
    assert!(kit.started().is_empty());
}

#[test]
fn with_the_host_up_one_call_adds_one_sentence_and_changes_no_row() {
    let entries = [added("call the venue", Doer::Person)];
    let mut down = kit_over(speaking(), &entries);
    let without = advice(&mut down);

    let mut up = kit_over(speaking(), &entries);
    up.ready();
    let first = advice(&mut up);
    assert_eq!(first.rows, without.rows);
    assert_eq!(kit_runs(&up), vec![explain_id(0)]);
    let again = advice(&mut up);
    assert_eq!(again, first);
    assert_eq!(
        kit_runs(&up),
        vec![explain_id(0)],
        "one call before the end"
    );
    let record = up
        .host
        .records()
        .into_iter()
        .find_map(|record| match record {
            thread_flow_ports::host::ToHost::Run {
                run, tools, system, ..
            } if run == explain_id(0) => Some((tools, system)),
            _ => None,
        })
        .expect("the dealer's call");
    assert!(record.0.is_empty(), "the dealer has no tools");
    assert!(!record.1.is_empty());
    up.host_says(thread_flow_ports::host::FromHost::Settled {
        run: explain_id(0),
        ending: thread_flow_ports::host::Ending::Done {
            text: String::from("Call the venue first."),
        },
        spent_ms: 3,
    });
    let second = advice(&mut up);
    assert_eq!(
        second.sentence.as_deref(),
        Some("Call the venue first."),
        "the sentence sits beside the advice"
    );
    assert_eq!(second.rows, without.rows, "only the sentence differs");
    assert_eq!(kit_runs(&up), vec![explain_id(0)], "one call for one wake");
}

fn kit_runs(kit: &Kit) -> Vec<String> {
    kit.started()
        .into_iter()
        .filter(|run| run.starts_with("explain-"))
        .collect()
}

/// `Advise` writes no entry, artifact, or assignment (`DEAL-write`).
#[test]
fn the_dealer_writes_nothing_to_the_store() {
    let entries = [added("call the venue", Doer::Person)];
    let mut kit = kit_over(settings(), &entries);
    let before = kit.store.appended().len();
    let _ = advice(&mut kit);
    assert_eq!(kit.store.appended().len(), before, "Advise is a view");
}

/// The advice is a view, and its type carries no field that could write anything
/// (`DEAL-write`).
#[test]
fn the_advice_is_a_view_the_screen_receives() {
    let mut kit = kit_over(settings(), &[added("call the venue", Doer::Person)]);
    let list = kit.list();
    assert_eq!(list.advice, advice(&mut kit));
}

#[test]
fn a_card_that_needs_nothing_is_never_given_a_move() {
    let entries = [added("a character is doing this", character()), promised(0)];
    let mut kit = kit_over(settings(), &entries);
    let view = advice(&mut kit);
    assert!(view.rows.is_empty());
}

#[test]
fn a_draft_with_nobody_is_not_advice_yet() {
    let mut kit = kit_over(settings(), &[common::drafted("draft", Doer::Nobody)]);
    assert!(advice(&mut kit).rows.is_empty());
}

#[test]
fn a_character_offer_is_not_a_person_move() {
    let entries = [
        added("book the room", character()),
        promised(0),
        moved(0, Party::Performer, Move::ReportDone),
    ];
    let mut kit = kit_over(settings(), &entries);
    let view = advice(&mut kit);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(row_of(&view, 0).rule, ATTN_ACCEPT);
    assert_eq!(row_of(&view, 0).action, Some(Action::Accept));
}
