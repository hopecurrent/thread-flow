// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card's history (`cards::history`, `CardView::history`): every entry
//! about the card, oldest first, with who wrote it, what happened, and the
//! doer events marked.

mod common;

use common::SharedStore;
use common::{
    added, at, by, character, character_writer, countered, drafted, lapsed, moved, part_of,
    priority, promised, reported, waits, what,
};
use thread_flow_domain::commitment::{Move, Party, Terms};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::scripts::Scripts;
use thread_flow_domain::task::{Doer, Needs, Sort};
use thread_flow_protocol::{HistoryKind, HistoryLine, LIMITS, Who};
use thread_flow_service::cards::{Session, card, history, load};

fn id(n: u64) -> TaskId {
    TaskId::numbered(n)
}

fn lines(entries: &[Entry], number: u64) -> Vec<HistoryLine> {
    history(entries, number, 1000).0
}

fn kinds(entries: &[Entry], number: u64) -> Vec<HistoryKind> {
    lines(entries, number)
        .into_iter()
        .map(|l| l.event)
        .collect()
}

fn doer_events(entries: &[Entry], number: u64) -> Vec<bool> {
    lines(entries, number)
        .into_iter()
        .map(|l| l.doer_event)
        .collect()
}

fn change(c: Change) -> Entry {
    by(Writer::Person, c)
}

#[test]
fn a_cards_life_reads_oldest_first_with_who_and_when() {
    let entries = [
        added("a", character()),
        promised(0),
        reported(0, "done it"),
        moved(0, Party::Requester, Move::Accept),
    ];
    let got = lines(&entries, 0);
    assert_eq!(
        got.iter().map(|l| l.event.clone()).collect::<Vec<_>>(),
        vec![
            HistoryKind::Added,
            HistoryKind::Promised,
            HistoryKind::ReportedDone {
                result: String::from("done it")
            },
            HistoryKind::Accepted,
        ]
    );
    assert_eq!(got[0].who, Who::Person);
    assert_eq!(
        got[1].who,
        Who::Character {
            name: String::from(common::CHARACTER)
        }
    );
    assert_eq!(got[0].at, "2026-11-21T12:00:00Z");
    assert!(got.iter().all(|l| !l.doer_event));
}

#[test]
fn only_entries_about_the_card_are_in_its_history() {
    let entries = [
        added("a", character()),
        added("b", character()),
        promised(1),
    ];
    assert_eq!(kinds(&entries, 0), vec![HistoryKind::Added]);
    assert_eq!(
        kinds(&entries, 1),
        vec![HistoryKind::Added, HistoryKind::Promised]
    );
}

#[test]
fn a_card_that_does_not_exist_has_no_history() {
    assert_eq!(history(&[added("a", character())], 5, 10), (Vec::new(), 0));
    assert_eq!(history(&[], 0, 10), (Vec::new(), 0));
}

#[test]
fn a_draft_is_numbered_among_the_cards_and_marked_drafted() {
    let entries = [
        added("a", character()),
        drafted("b", Doer::Nobody),
        promised(0),
    ];
    assert_eq!(kinds(&entries, 1), vec![HistoryKind::Drafted]);
    assert_eq!(kinds(&entries, 0).len(), 2);
}

#[test]
fn the_asking_of_a_draft_is_asked() {
    let entries = [
        drafted("a", character()),
        moved(0, Party::Requester, Move::Ask),
    ];
    assert_eq!(
        kinds(&entries, 0),
        vec![HistoryKind::Drafted, HistoryKind::Asked]
    );
}

#[test]
fn a_counter_carries_the_offer_and_accepting_it_is_accepting_terms() {
    let entries = [
        added("a", character()),
        countered(0, "by friday"),
        moved(0, Party::Requester, Move::Accept),
    ];
    assert_eq!(
        kinds(&entries, 0),
        vec![
            HistoryKind::Added,
            HistoryKind::Countered {
                offer: String::from("by friday")
            },
            HistoryKind::AcceptedTerms,
        ]
    );
}

#[test]
fn declined_released_handed_over_dropped_and_lapsed_are_doer_events() {
    let entries = [
        added("a", character()),
        moved(0, Party::Performer, Move::Decline),
        change(Change::GiveTo {
            task: id(0),
            doer: Doer::Person,
        }),
        promised(0),
        moved(0, Party::Performer, Move::Release),
        change(Change::Drop { task: id(0) }),
        change(Change::GiveTo {
            task: id(0),
            doer: character(),
        }),
        lapsed(0),
    ];
    assert_eq!(
        kinds(&entries, 0),
        vec![
            HistoryKind::Added,
            HistoryKind::Declined,
            HistoryKind::HandedOver { doer: Who::Person },
            HistoryKind::Promised,
            HistoryKind::Released,
            HistoryKind::Dropped,
            HistoryKind::HandedOver {
                doer: Who::Character {
                    name: String::from(common::CHARACTER)
                }
            },
            HistoryKind::Lapsed,
        ]
    );
    assert_eq!(
        doer_events(&entries, 0),
        vec![false, true, true, false, true, true, true, true]
    );
}

#[test]
fn the_other_entries_are_not_doer_events() {
    let entries = [
        added("a", character()),
        change(Change::Brief {
            task: id(0),
            brief: String::from("b"),
        }),
        change(Change::Needs {
            task: id(0),
            needs: Needs::new(vec![String::from("x")]).expect("a need"),
        }),
        change(Change::Scripts {
            task: id(0),
            scripts: Scripts::default(),
        }),
        priority(0, 4),
        change(Change::OwnPriority {
            task: id(0),
            priority: None,
        }),
        change(Change::SortAs {
            task: id(0),
            sort: Sort::Concrete,
        }),
        change(Change::Spend {
            task: id(0),
            ms: 90,
        }),
    ];
    assert_eq!(
        kinds(&entries, 0),
        vec![
            HistoryKind::Added,
            HistoryKind::Brief,
            HistoryKind::Needs,
            HistoryKind::Scripts,
            HistoryKind::Priority { priority: Some(4) },
            HistoryKind::Priority { priority: None },
            HistoryKind::Sorted,
            HistoryKind::Spent { ms: 90 },
        ]
    );
    assert!(doer_events(&entries, 0).iter().all(|d| !d));
}

#[test]
fn a_link_is_in_the_history_of_both_cards_with_the_other_card() {
    let entries = [
        added("a", character()),
        added("b", character()),
        added("c", character()),
        waits(0, 1),
        part_of(2, 0),
    ];
    assert_eq!(
        kinds(&entries, 0)[1..],
        [
            HistoryKind::Linked {
                other: 1,
                uses: true
            },
            HistoryKind::Linked {
                other: 2,
                uses: false
            },
        ]
    );
    assert_eq!(
        kinds(&entries, 1)[1..],
        [HistoryKind::Linked {
            other: 0,
            uses: false
        }]
    );
    assert_eq!(
        kinds(&entries, 2)[1..],
        [HistoryKind::Linked {
            other: 0,
            uses: false
        }]
    );
}

#[test]
fn the_history_keeps_the_newest_and_counts_the_rest() {
    let mut entries = vec![added("a", character())];
    (0..9).for_each(|p| {
        entries.push(priority(0, p));
    });
    let (got, more) = history(&entries, 0, 4);
    assert_eq!(more, 6);
    assert_eq!(got.len(), 4);
    assert_eq!(got[0].event, HistoryKind::Priority { priority: Some(5) });
    assert_eq!(got[3].event, HistoryKind::Priority { priority: Some(8) });
    let (all, none) = history(&entries, 0, 10);
    assert_eq!((all.len(), none), (10, 0));
    let (nothing, left) = history(&entries, 0, 0);
    assert_eq!((nothing.len(), left), (0, 10));
}

#[test]
fn an_entry_that_does_not_apply_ends_the_history() {
    let entries = [
        added("a", character()),
        promised(0),
        promised(0),
        priority(0, 1),
    ];
    assert_eq!(kinds(&entries, 0).len(), 2);
}

#[test]
fn the_card_view_holds_the_history_bounded_by_the_log_limit() {
    let mut entries = vec![added("a", character())];
    (0..(LIMITS.log_lines as i64 + 5)).for_each(|p| {
        entries.push(priority(0, p));
    });
    let board = load(&SharedStore::holding(&entries)).expect("it applies");
    let view = card(&board, 0, Session::default(), at()).expect("the card");
    assert_eq!(view.history.len(), LIMITS.log_lines);
    assert_eq!(view.history_more, 6);
}

#[test]
fn a_card_with_a_counter_move_without_terms_never_enters_the_store() {
    // `Make` of a counter is refused by the graph, so it has no line.
    let entries = [
        added("a", character()),
        by(
            character_writer(),
            Change::Make {
                task: id(0),
                by: Party::Performer,
                mv: Move::Counter,
            },
        ),
    ];
    assert_eq!(kinds(&entries, 0), vec![HistoryKind::Added]);
    let _ = (
        at(),
        what("x"),
        Terms {
            what: what("x"),
            by: None,
        },
    );
}
