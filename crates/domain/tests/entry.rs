// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! An entry, and the graph built from entries.

use std::time::{Duration, SystemTime};

use thread_flow_domain::commitment::{Move, NotAllowed, Party, State, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Refused, Writer, apply, replay};
use thread_flow_domain::graph::{BadEdge, Edge, Graph, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen, NotFree, Sort, Task};
use thread_flow_domain::usage::{MicroUsd, ModelUse, Priced, Usage};

mod h {
    use super::*;
    pub fn what(text: &str) -> What {
        What::new(text).expect("a short what")
    }
    pub fn terms(text: &str) -> Terms {
        Terms {
            what: what(text),
            by: None,
        }
    }
    pub fn character() -> Doer {
        Doer::Character { model: "m".into() }
    }
    pub fn add(text: &str) -> Change {
        c::add(text, DoneWhen::Person, Doer::Person)
    }
    pub fn entry(change: Change) -> Entry {
        Entry {
            writer: Writer::Person,
            at: SystemTime::UNIX_EPOCH,
            change,
        }
    }
    pub fn not_allowed(from: State, by: Party, mv: Move) -> Refused {
        Refused::Move(NotAllowed { from, by, mv })
    }
    pub fn state(g: &Graph, id: TaskId) -> State {
        at(g, id).commitment().state()
    }
    pub fn at(g: &Graph, id: TaskId) -> &Task {
        g.task(id).expect("a task")
    }
    pub fn run(g: &mut Graph, change: &Change) {
        apply(g, change).expect("a change that applies");
    }
}
use h::*;

mod c {
    use super::*;
    pub fn add(text: &str, done_when: DoneWhen, doer: Doer) -> Change {
        Change::Add {
            terms: terms(text),
            done_when,
            doer,
        }
    }
    pub fn link(from: TaskId, kind: Edge, to: TaskId) -> Change {
        Change::Link { from, kind, to }
    }
    pub fn make(task: TaskId, by: Party, mv: Move) -> Change {
        Change::Make { task, by, mv }
    }
    pub fn counter(task: TaskId, text: &str) -> Change {
        Change::Counter {
            task,
            offer: terms(text),
        }
    }
    pub fn report(task: TaskId, text: &str) -> Change {
        Change::ReportDone {
            task,
            result: what(text),
        }
    }
    pub fn lapse(task: TaskId) -> Change {
        Change::Lapse { task }
    }
    pub fn give(task: TaskId, doer: Doer) -> Change {
        Change::GiveTo { task, doer }
    }
    pub fn sort(task: TaskId, sort: Sort) -> Change {
        Change::SortAs { task, sort }
    }
    pub fn prio(task: TaskId, priority: Option<i64>) -> Change {
        Change::OwnPriority { task, priority }
    }
    pub fn spend(task: TaskId, ms: u64) -> Change {
        Change::Spend { task, ms }
    }
    pub fn uses(task: TaskId, micros: u64) -> Change {
        Change::Use {
            task,
            run: String::from("card-0"),
            used: ModelUse {
                model: String::from("openrouter/a/b"),
                usage: Usage::one(Priced::Billed(MicroUsd::new(micros))),
                ..ModelUse::default()
            },
        }
    }
    pub fn promise(task: TaskId) -> Change {
        make(task, Party::Performer, Move::Promise)
    }
}

/// A graph of `n` tasks built by `apply`, and their names.
fn graph(n: usize) -> (Graph, Vec<TaskId>) {
    let mut g = Graph::new();
    (0..n).into_iter().for_each(|i| {
        apply(&mut g, &add(&format!("task {i}"))).expect("an add");
    });
    let ids = g.ids();
    (g, ids)
}

/// Everything a graph shows, to compare two graphs.
fn view(g: &Graph) -> Vec<String> {
    let one = |id| (g.task(id), g.larger(id), g.parts(id), g.waits_on(id));
    g.ids()
        .into_iter()
        .map(|id| format!("{:?}", one(id)))
        .collect()
}

fn refused_and_unchanged(g: &mut Graph, change: &Change, reason: Refused) {
    let before = view(g);
    assert_eq!(apply(g, change), Err(reason));
    assert_eq!(view(g), before);
}

#[test]
fn add_puts_a_new_task_in_the_graph_with_its_values() {
    let mut g = Graph::new();
    let change = c::add("write it", DoneWhen::LargerTask, character());
    assert_eq!(apply(&mut g, &change), Ok(()));
    let t = g.task(TaskId::numbered(0)).expect("the task");
    assert_eq!(t.what(), &what("write it"));
    assert_eq!(t.done_when(), DoneWhen::LargerTask);
    assert_eq!(t.doer(), &character());
    assert_eq!(t.commitment().state(), State::Requested);
}

#[test]
fn add_of_a_check_task_sorts_it_concrete() {
    let mut g = Graph::new();
    apply(&mut g, &c::add("check it", DoneWhen::Check, Doer::Person)).expect("an add");
    assert_eq!(at(&g, TaskId::numbered(0)).sort(), Sort::Concrete);
}

#[test]
fn link_of_part_of_makes_the_target_the_larger_task() {
    let (mut g, t) = graph(2);
    assert_eq!(apply(&mut g, &c::link(t[0], Edge::PartOf, t[1])), Ok(()));
    assert_eq!(g.larger(t[0]), Some(t[1]));
}

#[test]
fn link_of_waits_on_makes_the_target_a_task_waited_on() {
    let (mut g, t) = graph(2);
    assert_eq!(apply(&mut g, &c::link(t[0], Edge::WaitsOn, t[1])), Ok(()));
    assert_eq!(g.waits_on(t[0]), vec![t[1]]);
}

#[test]
fn a_link_of_a_task_to_itself_is_refused_and_changes_nothing() {
    let (mut g, t) = graph(2);
    let itself = c::link(t[0], Edge::WaitsOn, t[0]);
    refused_and_unchanged(&mut g, &itself, Refused::Edge(BadEdge::Itself));
}

#[test]
fn a_link_that_closes_a_cycle_is_refused_and_changes_nothing() {
    let (mut g, t) = graph(2);
    run(&mut g, &c::link(t[0], Edge::WaitsOn, t[1]));
    let back = c::link(t[1], Edge::PartOf, t[0]);
    refused_and_unchanged(&mut g, &back, Refused::Edge(BadEdge::Cycle));
}

#[test]
fn a_link_from_an_unknown_task_comes_back_inside_edge() {
    let (mut g, t) = graph(1);
    let ghost = TaskId::numbered(1);
    let reason = Refused::Edge(BadEdge::Unknown(ghost));
    refused_and_unchanged(&mut g, &c::link(ghost, Edge::WaitsOn, t[0]), reason);
}

#[test]
fn a_link_to_an_unknown_task_comes_back_inside_edge() {
    let (mut g, t) = graph(1);
    let ghost = TaskId::numbered(1);
    let reason = Refused::Edge(BadEdge::Unknown(ghost));
    refused_and_unchanged(&mut g, &c::link(t[0], Edge::WaitsOn, ghost), reason);
}

#[test]
fn make_moves_the_commitment_of_that_task_only() {
    let (mut g, t) = graph(2);
    assert_eq!(apply(&mut g, &c::promise(t[1])), Ok(()));
    assert_eq!(state(&g, t[1]), State::Promised);
    assert_eq!(state(&g, t[0]), State::Requested);
}

#[test]
fn a_move_the_commitment_refuses_comes_back_as_move_and_changes_nothing() {
    let (mut g, t) = graph(1);
    let bad = c::make(t[0], Party::Requester, Move::Accept);
    let reason = not_allowed(State::Requested, Party::Requester, Move::Accept);
    refused_and_unchanged(&mut g, &bad, reason);
}

#[test]
fn make_with_a_counter_is_refused_without_terms_and_never_panics() {
    let (mut g, t) = graph(1);
    let counter = c::make(t[0], Party::Performer, Move::Counter);
    refused_and_unchanged(&mut g, &counter, Refused::NoTerms);
}

#[test]
fn make_names_an_unknown_task_before_no_terms() {
    let (mut g, _) = graph(1);
    let ghost = TaskId::numbered(1);
    let change = c::make(ghost, Party::Performer, Move::Counter);
    refused_and_unchanged(&mut g, &change, Refused::Unknown(ghost));
}

#[test]
fn counter_offers_terms_to_the_requester() {
    let (mut g, t) = graph(1);
    assert_eq!(apply(&mut g, &c::counter(t[0], "less")), Ok(()));
    assert_eq!(state(&g, t[0]), State::Countered);
    let offer = at(&g, t[0]).commitment().offer().cloned();
    assert_eq!(offer, Some(terms("less")));
}

#[test]
fn a_refused_counter_comes_back_as_move_and_changes_nothing() {
    let (mut g, t) = graph(1);
    run(&mut g, &c::promise(t[0]));
    let reason = not_allowed(State::Promised, Party::Performer, Move::Counter);
    refused_and_unchanged(&mut g, &c::counter(t[0], "less"), reason);
}

#[test]
fn report_done_moves_the_commitment_and_keeps_the_result() {
    let (mut g, t) = graph(1);
    run(&mut g, &c::promise(t[0]));
    assert_eq!(apply(&mut g, &c::report(t[0], "it is done")), Ok(()));
    assert_eq!(state(&g, t[0]), State::ReportedDone);
    assert_eq!(at(&g, t[0]).result(), Some(&what("it is done")));
}

#[test]
fn a_refused_report_comes_back_as_move_and_keeps_no_result() {
    let (mut g, t) = graph(1);
    let reason = not_allowed(State::Requested, Party::Performer, Move::ReportDone);
    refused_and_unchanged(&mut g, &c::report(t[0], "early"), reason);
    assert_eq!(at(&g, t[0]).result(), None);
}

#[test]
fn lapse_lapses_an_open_commitment() {
    let (mut g, t) = graph(1);
    assert_eq!(apply(&mut g, &c::lapse(t[0])), Ok(()));
    assert_eq!(state(&g, t[0]), State::Lapsed);
}

#[test]
fn lapse_leaves_an_ended_commitment_as_it_is() {
    let (mut g, t) = graph(1);
    run(&mut g, &c::make(t[0], Party::Requester, Move::Withdraw));
    assert_eq!(apply(&mut g, &c::lapse(t[0])), Ok(()));
    assert_eq!(state(&g, t[0]), State::Withdrawn);
}

#[test]
fn give_to_changes_the_doer_of_a_free_task() {
    let (mut g, t) = graph(1);
    assert_eq!(apply(&mut g, &c::give(t[0], character())), Ok(()));
    assert_eq!(at(&g, t[0]).doer(), &character());
}

#[test]
fn give_to_a_held_task_comes_back_as_not_free_and_changes_nothing() {
    let (mut g, t) = graph(1);
    run(&mut g, &c::promise(t[0]));
    let state = State::Promised;
    let reason = Refused::NotFree(NotFree { state });
    refused_and_unchanged(&mut g, &c::give(t[0], character()), reason);
}

#[test]
fn sort_as_keeps_the_finding() {
    let (mut g, t) = graph(1);
    assert_eq!(apply(&mut g, &c::sort(t[0], Sort::Abstract)), Ok(()));
    assert_eq!(at(&g, t[0]).sort(), Sort::Abstract);
}

#[test]
fn own_priority_sets_the_priority() {
    let (mut g, t) = graph(1);
    run(&mut g, &c::prio(t[0], Some(-4)));
    assert_eq!(at(&g, t[0]).own_priority(), Some(-4));
}

#[test]
fn own_priority_of_none_takes_the_priority_away() {
    let (mut g, t) = graph(1);
    run(&mut g, &c::prio(t[0], Some(-4)));
    run(&mut g, &c::prio(t[0], None));
    assert_eq!(at(&g, t[0]).own_priority(), None);
}

#[test]
fn spend_adds_milliseconds() {
    let (mut g, t) = graph(1);
    run(&mut g, &c::spend(t[0], 40));
    run(&mut g, &c::spend(t[0], 2));
    assert_eq!(at(&g, t[0]).spent_ms(), 42);
}

#[test]
fn spend_stops_at_the_largest_number() {
    let (mut g, t) = graph(1);
    run(&mut g, &c::spend(t[0], 40));
    run(&mut g, &c::spend(t[0], u64::MAX));
    assert_eq!(at(&g, t[0]).spent_ms(), u64::MAX);
}

#[test]
fn a_use_adds_its_request_to_the_task_and_to_no_other() {
    let (mut g, t) = graph(2);
    run(&mut g, &c::uses(t[0], 40));
    run(&mut g, &c::uses(t[0], 2));
    assert_eq!(
        (at(&g, t[0]).usage(), at(&g, t[1]).usage()),
        (
            Usage {
                requests: 2,
                cost: MicroUsd::new(42),
                ..Usage::default()
            },
            Usage::default()
        )
    );
}

#[test]
fn every_change_on_a_task_the_graph_lacks_is_unknown() {
    let (mut g, _) = graph(1);
    let t = TaskId::numbered(1);
    let changes = [
        c::promise(t),
        c::counter(t, "x"),
        c::report(t, "x"),
        c::lapse(t),
        c::give(t, Doer::Person),
        c::sort(t, Sort::Concrete),
        c::prio(t, Some(1)),
        c::spend(t, 1),
        c::uses(t, 1),
    ];
    changes.iter().for_each(|change| {
        refused_and_unchanged(&mut g, change, Refused::Unknown(t));
    });
}

#[test]
fn replay_of_no_entry_is_a_graph_with_no_task() {
    assert!(replay(&[]).expect("a graph").ids().is_empty());
}

#[test]
fn replay_applies_the_changes_in_order() {
    let (a, b) = (TaskId::numbered(0), TaskId::numbered(1));
    let entries = [
        entry(add("first")),
        entry(add("second")),
        entry(c::link(a, Edge::PartOf, b)),
        entry(c::promise(a)),
    ];
    let g = replay(&entries).expect("a graph");
    assert_eq!(g.ids(), vec![a, b]);
    assert_eq!(g.larger(a), Some(b));
    assert_eq!(state(&g, a), State::Promised);
}

#[test]
fn replay_ignores_the_writer_and_the_time() {
    let mut other = entry(add("only"));
    other.writer = Writer::Character("scribe".into());
    other.at = SystemTime::UNIX_EPOCH + Duration::from_secs(9);
    let plain = replay(&[entry(add("only"))]).expect("a graph");
    assert_eq!(view(&replay(&[other]).expect("a graph")), view(&plain));
}

#[test]
fn replay_stops_at_the_first_refused_change_and_names_its_place() {
    let a = TaskId::numbered(0);
    let entries = [
        entry(add("first")),
        entry(c::link(a, Edge::WaitsOn, a)),
        entry(c::link(a, Edge::WaitsOn, TaskId::numbered(7))),
    ];
    let reason = Refused::Edge(BadEdge::Itself);
    assert_eq!(replay(&entries).err(), Some((1, reason)));
}

#[test]
fn replay_counts_the_first_entry_as_place_0() {
    let ghost = TaskId::numbered(0);
    let entries = [entry(c::lapse(ghost))];
    let reason = Refused::Unknown(ghost);
    assert_eq!(replay(&entries).err(), Some((0, reason)));
}

#[test]
fn a_finding_is_a_record_about_a_task_and_changes_nothing_else() {
    use thread_flow_domain::commitment::{Terms, What};
    use thread_flow_domain::entry::{Change, apply};
    use thread_flow_domain::graph::{Graph, TaskId};
    use thread_flow_domain::task::{Doer, DoneWhen};
    let mut graph = Graph::new();
    let add = Change::Add {
        terms: Terms {
            what: What::new("book the room").expect("a title"),
            by: None,
        },
        done_when: DoneWhen::Person,
        doer: Doer::Person,
    };
    apply(&mut graph, &add).expect("the card");
    let before = graph.task(TaskId::numbered(0)).cloned().expect("the card");
    let finding = Change::Finding {
        task: TaskId::numbered(0),
        about: String::from("run"),
        note: String::from("the model host is gone"),
    };
    apply(&mut graph, &finding).expect("a finding applies to its card");
    assert_eq!(
        graph.task(TaskId::numbered(0)),
        Some(&before),
        "a finding changes nothing about the card"
    );
    // A finding about no card is refused, since every record is about one.
    let nowhere = Change::Finding {
        task: TaskId::numbered(9),
        about: String::from("run"),
        note: String::from("gone"),
    };
    assert!(apply(&mut graph, &nowhere).is_err());
}
