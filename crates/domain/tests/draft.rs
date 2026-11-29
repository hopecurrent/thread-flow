// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card's draft phase, a doer of nobody, the brief, the needs, and the
//! drop.

use std::time::{Duration, UNIX_EPOCH};
use thread_flow_domain::commitment::{Move, Party, State, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer, apply, replay};
use thread_flow_domain::graph::{Graph, TaskId};
use thread_flow_domain::task::{BadNeed, Doer, DoneWhen, NEED_BYTES, Needs, Task};
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::Store;

fn terms(text: &str) -> Terms {
    Terms {
        what: What::new(text).expect("a what"),
        by: None,
    }
}

fn draft(text: &str, doer: Doer) -> Change {
    Change::Draft {
        terms: terms(text),
        done_when: DoneWhen::Person,
        doer,
        evidence: None,
        author: None,
    }
}

fn add(text: &str, doer: Doer) -> Change {
    Change::Add {
        terms: terms(text),
        done_when: DoneWhen::Person,
        doer,
    }
}

fn make(task: u64, by: Party, mv: Move) -> Change {
    Change::Make {
        task: TaskId::numbered(task),
        by,
        mv,
    }
}

fn graph_of(changes: &[Change]) -> Graph {
    let mut graph = Graph::new();
    changes.iter().for_each(|change| {
        apply(&mut graph, change).expect("each change applies");
    });
    graph
}

fn task(graph: &Graph, number: u64) -> &Task {
    graph.task(TaskId::numbered(number)).expect("the task")
}

fn needs(list: &[&str]) -> Needs {
    Needs::new(list.iter().map(|n| (*n).to_owned()).collect()).expect("good needs")
}

// ------------------------------------------------------------------ draft

#[test]
fn task_new_a_draft_starts_in_the_draft_state() {
    let graph = graph_of(&[draft("book the hall", Doer::Person)]);
    assert_eq!(task(&graph, 0).commitment().state(), State::Draft);
    assert_eq!(task(&graph, 0).doer(), &Doer::Person);
}

#[test]
fn task_new_an_add_still_starts_requested() {
    let graph = graph_of(&[add("book the hall", Doer::Person)]);
    assert_eq!(task(&graph, 0).commitment().state(), State::Requested);
}

#[test]
fn task_moves_the_requester_asks_for_a_draft_and_it_is_requested() {
    let graph = graph_of(&[
        draft("book the hall", Doer::Person),
        make(0, Party::Requester, Move::Ask),
    ]);
    assert_eq!(task(&graph, 0).commitment().state(), State::Requested);
}

#[test]
fn task_moves_the_requester_withdraws_a_draft() {
    let graph = graph_of(&[
        draft("book the hall", Doer::Person),
        make(0, Party::Requester, Move::Withdraw),
    ]);
    assert_eq!(task(&graph, 0).commitment().state(), State::Withdrawn);
}

#[test]
fn task_moves_no_other_move_leaves_a_draft() {
    [
        (Party::Performer, Move::Promise),
        (Party::Performer, Move::Decline),
        (Party::Performer, Move::ReportDone),
        (Party::Performer, Move::Ask),
        (Party::Requester, Move::Accept),
        (Party::Requester, Move::Reject),
    ]
    .into_iter()
    .for_each(|(by, mv)| {
        let mut graph = graph_of(&[draft("book the hall", Doer::Person)]);
        assert!(
            apply(&mut graph, &make(0, by, mv)).is_err(),
            "{by:?} {mv:?}"
        );
        assert_eq!(task(&graph, 0).commitment().state(), State::Draft);
    });
}

#[test]
fn task_moves_ask_is_refused_from_every_state_but_a_draft() {
    let mut graph = graph_of(&[add("book the hall", Doer::Person)]);
    assert!(apply(&mut graph, &make(0, Party::Requester, Move::Ask)).is_err());
}

#[test]
fn task_states_a_draft_has_not_ended() {
    assert!(!State::Draft.is_ended());
}

// ----------------------------------------------------------------- nobody

#[test]
fn task_doer_a_task_may_have_nobody_as_its_doer() {
    let graph = graph_of(&[add("book the hall", Doer::Nobody)]);
    assert_eq!(task(&graph, 0).doer(), &Doer::Nobody);
}

// ------------------------------------------------------------------- drop

#[test]
fn task_drop_leaves_nobody_and_brings_a_held_task_back_to_requested() {
    let held = [
        vec![],
        vec![make(0, Party::Performer, Move::Promise)],
        vec![Change::Counter {
            task: TaskId::numbered(0),
            offer: terms("next week"),
        }],
        vec![
            make(0, Party::Performer, Move::Promise),
            Change::ReportDone {
                task: TaskId::numbered(0),
                result: What::new("booked").expect("a result"),
            },
        ],
    ];
    held.into_iter().for_each(|moves| {
        let mut changes = vec![add("book the hall", Doer::Person)];
        changes.extend(moves);
        changes.push(Change::Drop {
            task: TaskId::numbered(0),
        });
        let graph = graph_of(&changes);
        assert_eq!(task(&graph, 0).doer(), &Doer::Nobody);
        assert_eq!(task(&graph, 0).commitment().state(), State::Requested);
        assert_eq!(task(&graph, 0).what().as_str(), "book the hall");
    });
}

#[test]
fn task_drop_keeps_a_draft_a_draft() {
    let graph = graph_of(&[
        draft("book the hall", Doer::Person),
        Change::Drop {
            task: TaskId::numbered(0),
        },
    ]);
    assert_eq!(task(&graph, 0).doer(), &Doer::Nobody);
    assert_eq!(task(&graph, 0).commitment().state(), State::Draft);
}

#[test]
fn task_drop_keeps_an_ended_task_ended() {
    let graph = graph_of(&[
        add("book the hall", Doer::Person),
        make(0, Party::Performer, Move::Decline),
        Change::Drop {
            task: TaskId::numbered(0),
        },
    ]);
    assert_eq!(task(&graph, 0).commitment().state(), State::Declined);
    assert_eq!(task(&graph, 0).doer(), &Doer::Nobody);
}

#[test]
fn task_drop_on_an_unknown_task_is_refused() {
    let mut graph = Graph::new();
    let drop = Change::Drop {
        task: TaskId::numbered(3),
    };
    assert!(apply(&mut graph, &drop).is_err());
}

// ---------------------------------------------------------- brief, needs

/// A new task holds an empty brief and no needs (`TASK-holds`).
#[test]
fn a_new_task_has_an_empty_brief_and_no_needs() {
    let graph = graph_of(&[add("book the hall", Doer::Person)]);
    assert_eq!(task(&graph, 0).brief(), "");
    assert!(task(&graph, 0).needs().is_empty());
}

#[test]
fn the_brief_and_the_needs_go_in_place_of_the_last() {
    let id = TaskId::numbered(0);
    let graph = graph_of(&[
        add("book the hall", Doer::Person),
        Change::Brief {
            task: id,
            brief: String::from("first"),
        },
        Change::Brief {
            task: id,
            brief: "for forty people, with a kitchen\n".repeat(500),
        },
        Change::Needs {
            task: id,
            needs: needs(&["can make a phone call"]),
        },
        Change::Needs {
            task: id,
            needs: needs(&["is in town on Tuesday", "can sign for a deposit"]),
        },
    ]);
    assert!(task(&graph, 0).brief().starts_with("for forty people"));
    assert_eq!(task(&graph, 0).brief().len(), 33 * 500);
    assert_eq!(
        task(&graph, 0).needs(),
        ["is in town on Tuesday", "can sign for a deposit"]
    );
}

#[test]
fn task_needs_a_need_is_bounded_holds_no_control_character_and_comes_once() {
    ["", "   ", "a\nb", "a\tb", &"x".repeat(NEED_BYTES + 1)]
        .into_iter()
        .for_each(|bad| {
            assert_eq!(
                Needs::new(vec![bad.to_owned()]),
                Err(BadNeed(bad.to_owned())),
                "{bad:?}"
            );
        });
    assert_eq!(
        Needs::new(vec![String::from("a"), String::from("a")]),
        Err(BadNeed(String::from("a")))
    );
    assert!(Needs::new(vec!["x".repeat(NEED_BYTES)]).is_ok());
}

// ------------------------------------------------------------------ store

#[test]
fn the_sqlite_store_keeps_every_new_change_and_nobody() {
    let path = std::env::temp_dir().join(format!("gt_draft_{}.db", std::process::id()));
    drop(std::fs::remove_file(&path));
    let id = TaskId::numbered(0);
    let at = UNIX_EPOCH + Duration::from_secs(1_795_262_400);
    let entries: Vec<Entry> = [
        draft("book the hall", Doer::Nobody),
        retitle(0, "book the big hall"),
        Change::Brief {
            task: id,
            brief: String::from("for forty\npeople"),
        },
        Change::Brief {
            task: id,
            brief: String::new(),
        },
        Change::Needs {
            task: id,
            needs: needs(&["can call", "has a car"]),
        },
        Change::Needs {
            task: id,
            needs: needs(&[]),
        },
        make(0, Party::Requester, Move::Ask),
        Change::GiveTo {
            task: id,
            doer: Doer::Character {
                model: String::from("helper"),
            },
        },
        Change::Drop { task: id },
        add("order lunch", Doer::Nobody),
    ]
    .into_iter()
    .map(|change| Entry {
        writer: Writer::Person,
        at,
        change,
    })
    .collect();
    {
        let mut store = SqliteStore::open(&path).expect("open");
        entries.iter().for_each(|entry| {
            store.append(entry).expect("append");
        });
    }
    let store = SqliteStore::open(&path).expect("open again");
    let read = store.entries().expect("read");
    assert_eq!(read, entries);
    let graph = replay(&read).expect("replays");
    assert_eq!(task(&graph, 0).what().as_str(), "book the big hall");
    assert_eq!(task(&graph, 0).doer(), &Doer::Nobody);
    assert_eq!(task(&graph, 0).commitment().state(), State::Requested);
    assert_eq!(task(&graph, 1).doer(), &Doer::Nobody);
    drop(std::fs::remove_file(&path));
}

// ---------------------------------------------------------------- retitle

fn retitle(task: u64, text: &str) -> Change {
    Change::Retitle {
        task: TaskId::numbered(task),
        what: What::new(text).expect("a what"),
    }
}

#[test]
fn task_retitle_changes_the_title_of_a_draft_and_keeps_the_due_time() {
    let due = UNIX_EPOCH + Duration::from_secs(99);
    let mut graph = Graph::new();
    let change = Change::Draft {
        terms: Terms {
            what: What::new("hall").expect("a what"),
            by: Some(due),
        },
        done_when: DoneWhen::Person,
        doer: Doer::Nobody,
        evidence: None,
        author: None,
    };
    apply(&mut graph, &change).expect("draft");
    apply(&mut graph, &retitle(0, "book the hall")).expect("retitle");
    let task = task(&graph, 0);
    assert_eq!(task.what().as_str(), "book the hall");
    assert_eq!(task.commitment().terms().by, Some(due));
    assert_eq!(task.commitment().state(), State::Draft);
}

#[test]
fn task_retitle_may_come_again() {
    let mut graph = graph_of(&[draft("a", Doer::Nobody)]);
    apply(&mut graph, &retitle(0, "b")).expect("first");
    apply(&mut graph, &retitle(0, "c")).expect("second");
    assert_eq!(task(&graph, 0).what().as_str(), "c");
}

#[test]
fn task_retitle_is_refused_once_the_draft_is_asked_for_and_changes_nothing() {
    let mut graph = graph_of(&[
        draft("a", Doer::Person),
        make(0, Party::Requester, Move::Ask),
    ]);
    let before = graph.clone();
    let refused = apply(&mut graph, &retitle(0, "b")).expect_err("refused");
    assert_eq!(
        refused,
        thread_flow_domain::entry::Refused::NotDraft(thread_flow_domain::commitment::NotDraft {
            state: State::Requested
        })
    );
    assert_eq!(task(&graph, 0), task(&before, 0));
}

#[test]
fn task_retitle_is_refused_on_a_card_made_by_an_add() {
    let mut graph = graph_of(&[add("a", Doer::Person)]);
    assert!(apply(&mut graph, &retitle(0, "b")).is_err());
    assert_eq!(task(&graph, 0).what().as_str(), "a");
}

#[test]
fn task_retitle_is_refused_on_a_withdrawn_draft() {
    let mut graph = graph_of(&[
        draft("a", Doer::Person),
        make(0, Party::Requester, Move::Withdraw),
    ]);
    assert!(apply(&mut graph, &retitle(0, "b")).is_err());
}

#[test]
fn task_retitle_of_an_unknown_task_is_refused() {
    let mut graph = Graph::new();
    assert_eq!(
        apply(&mut graph, &retitle(3, "b")),
        Err(thread_flow_domain::entry::Refused::Unknown(
            TaskId::numbered(3)
        ))
    );
}

// ------------------------------------------------- hand over a draft

#[test]
fn task_hand_over_a_draft_changes_its_doer_and_it_stays_a_draft() {
    let mut graph = graph_of(&[draft("a", Doer::Nobody)]);
    let character = Doer::Character {
        model: String::from("helper"),
    };
    apply(
        &mut graph,
        &Change::GiveTo {
            task: TaskId::numbered(0),
            doer: character.clone(),
        },
    )
    .expect("hand over");
    assert_eq!(task(&graph, 0).doer(), &character);
    assert_eq!(task(&graph, 0).commitment().state(), State::Draft);
    apply(&mut graph, &make(0, Party::Requester, Move::Ask)).expect("ask");
    assert_eq!(task(&graph, 0).commitment().state(), State::Requested);
}

#[test]
fn task_hand_over_is_still_refused_when_held() {
    let mut graph = graph_of(&[
        add("a", Doer::Person),
        make(0, Party::Performer, Move::Promise),
    ]);
    let give = Change::GiveTo {
        task: TaskId::numbered(0),
        doer: Doer::Nobody,
    };
    assert!(apply(&mut graph, &give).is_err());
}
