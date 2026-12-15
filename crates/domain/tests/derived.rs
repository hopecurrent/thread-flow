// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What the code works out from the task graph: level, ready, waiting, and
//! the order of work.

use std::time::SystemTime;
use thread_flow_domain::commitment::{Move, Party, Terms, What};
use thread_flow_domain::derived::{by_priority, cost, level, ready, waiting};
use thread_flow_domain::graph::{Edge, Graph, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen, Task};
use thread_flow_domain::usage::{
    CallEnd, Caller, MicroUsd, ModelCall, ModelUse, Priced, Usage, fold,
};

/// A graph of `n` tasks, every one requested, and their names in the order added.
fn graph(n: usize) -> (Graph, Vec<TaskId>) {
    let mut g = Graph::new();
    let ids = (0..n)
        .map(|i| {
            let what = What::new(&format!("task {i}")).expect("a short what");
            g.add(Task::new(
                Terms { what, by: None },
                DoneWhen::Person,
                Doer::Person,
            ))
        })
        .collect();
    (g, ids)
}

/// A name the graph does not know: one from a larger graph.
fn stranger(g: &Graph) -> TaskId {
    let (_, ids) = graph(g.ids().len() + 1);
    ids[ids.len() - 1]
}

fn link(g: &mut Graph, from: TaskId, kind: Edge, to: TaskId) {
    g.link(from, kind, to).expect("an edge");
}

fn moves(g: &mut Graph, id: TaskId, steps: &[(Party, Move)]) {
    let t = g.task_mut(id).expect("a task");
    steps.iter().for_each(|&(by, mv)| {
        if mv == Move::ReportDone {
            t.report_done(What::new("done").expect("a short what"))
                .expect("a report");
        } else {
            t.make(by, mv).expect("an allowed move");
        }
    });
}

const PROMISE: (Party, Move) = (Party::Performer, Move::Promise);
const DONE: (Party, Move) = (Party::Performer, Move::ReportDone);
const ACCEPT: (Party, Move) = (Party::Requester, Move::Accept);
const RELEASE: (Party, Move) = (Party::Performer, Move::Release);
const MAIN: [(Party, Move); 3] = [PROMISE, DONE, ACCEPT];

fn prioritise(g: &mut Graph, id: TaskId, p: Option<i64>) {
    g.task_mut(id).expect("a task").set_own_priority(p);
}

#[test]
fn each_part_of_edge_up_to_the_top_adds_one_level_from_zero() {
    let (mut g, t) = graph(3);
    link(&mut g, t[1], Edge::PartOf, t[0]);
    link(&mut g, t[2], Edge::PartOf, t[1]);
    let levels = (level(&g, t[0]), level(&g, t[1]), level(&g, t[2]));
    assert_eq!(levels, (Some(0), Some(1), Some(2)));
}

#[test]
fn waits_on_edges_add_no_level() {
    let (mut g, t) = graph(2);
    link(&mut g, t[1], Edge::WaitsOn, t[0]);
    assert_eq!((level(&g, t[0]), level(&g, t[1])), (Some(0), Some(0)));
}

#[test]
fn a_task_the_graph_does_not_know_has_no_level() {
    let (g, _) = graph(1);
    assert_eq!(level(&g, stranger(&g)), None);
}

#[test]
fn a_task_that_waits_on_nothing_and_has_not_ended_is_ready() {
    let (mut g, t) = graph(2);
    moves(&mut g, t[1], &[PROMISE]);
    assert!(ready(&g, t[0]) && ready(&g, t[1]));
}

#[test]
fn a_task_whose_commitment_has_ended_is_not_ready() {
    let (mut g, t) = graph(2);
    moves(&mut g, t[0], &MAIN);
    moves(&mut g, t[1], &[PROMISE, RELEASE]);
    assert!(!ready(&g, t[0]) && !ready(&g, t[1]));
}

#[test]
fn a_task_that_waits_on_an_accepted_task_is_ready() {
    let (mut g, t) = graph(2);
    link(&mut g, t[1], Edge::WaitsOn, t[0]);
    moves(&mut g, t[0], &MAIN);
    assert!(ready(&g, t[1]));
}

#[test]
fn a_task_that_waits_on_a_task_ended_or_done_but_not_accepted_is_not_ready() {
    let (mut g, t) = graph(4);
    link(&mut g, t[2], Edge::WaitsOn, t[0]);
    link(&mut g, t[3], Edge::WaitsOn, t[1]);
    moves(&mut g, t[0], &[PROMISE, DONE]);
    moves(&mut g, t[1], &[PROMISE, RELEASE]);
    assert!(!ready(&g, t[2]) && !ready(&g, t[3]));
}

#[test]
fn a_task_is_not_ready_until_every_task_it_waits_on_is_accepted() {
    let (mut g, t) = graph(3);
    link(&mut g, t[2], Edge::WaitsOn, t[0]);
    link(&mut g, t[2], Edge::WaitsOn, t[1]);
    moves(&mut g, t[0], &MAIN);
    assert!(!ready(&g, t[2]));
    moves(&mut g, t[1], &MAIN);
    assert!(ready(&g, t[2]));
}

#[test]
fn readiness_follows_only_the_tasks_a_task_waits_on() {
    let (mut g, t) = graph(3);
    link(&mut g, t[1], Edge::WaitsOn, t[0]);
    link(&mut g, t[2], Edge::PartOf, t[0]);
    assert!(ready(&g, t[0]));
    assert!(ready(&g, t[2]));
}

#[test]
fn a_task_the_graph_does_not_know_is_not_ready() {
    let (g, _) = graph(1);
    assert!(!ready(&g, stranger(&g)));
}

#[test]
fn nobody_waits_on_a_task_with_no_waits_on_edge_to_it() {
    let (mut g, t) = graph(2);
    link(&mut g, t[0], Edge::WaitsOn, t[1]);
    assert_eq!(waiting(&g, t[0]), 0);
}

#[test]
fn waiting_counts_tasks_that_wait_directly_and_through_others() {
    let (mut g, t) = graph(4);
    link(&mut g, t[1], Edge::WaitsOn, t[0]);
    link(&mut g, t[2], Edge::WaitsOn, t[1]);
    link(&mut g, t[3], Edge::WaitsOn, t[0]);
    assert_eq!((waiting(&g, t[0]), waiting(&g, t[1])), (3, 1));
}

#[test]
fn a_task_reached_along_two_paths_counts_once() {
    let (mut g, t) = graph(4);
    link(&mut g, t[1], Edge::WaitsOn, t[0]);
    link(&mut g, t[2], Edge::WaitsOn, t[0]);
    link(&mut g, t[3], Edge::WaitsOn, t[1]);
    link(&mut g, t[3], Edge::WaitsOn, t[2]);
    assert_eq!(waiting(&g, t[0]), 3);
}

#[test]
fn an_ended_task_counts_for_nothing_but_the_count_passes_through_it() {
    let (mut g, t) = graph(3);
    link(&mut g, t[1], Edge::WaitsOn, t[0]);
    link(&mut g, t[2], Edge::WaitsOn, t[1]);
    moves(&mut g, t[1], &[PROMISE, RELEASE]);
    assert_eq!(waiting(&g, t[0]), 1);
}

#[test]
fn part_of_edges_add_nothing_to_waiting() {
    let (mut g, t) = graph(3);
    link(&mut g, t[1], Edge::PartOf, t[0]);
    link(&mut g, t[2], Edge::WaitsOn, t[1]);
    assert_eq!(waiting(&g, t[0]), 0);
}

#[test]
fn nobody_waits_on_a_task_the_graph_does_not_know() {
    let (g, _) = graph(1);
    assert_eq!(waiting(&g, stranger(&g)), 0);
}

#[test]
fn an_empty_graph_has_no_work() {
    assert_eq!(by_priority(&Graph::new()), Vec::<TaskId>::new());
}

#[test]
fn the_order_holds_only_ready_tasks() {
    let (mut g, t) = graph(4);
    moves(&mut g, t[0], &MAIN);
    link(&mut g, t[2], Edge::WaitsOn, t[1]);
    assert_eq!(by_priority(&g), vec![t[1], t[3]]);
}

// The owner's rule (C-pass-keys, Nov 21): zero and above come first, then
// none, then below zero. Before that day a priority below zero came first,
// which left no way to put a task after the tasks with no priority.
#[test]
fn a_task_with_an_own_priority_at_or_above_zero_comes_before_one_with_none() {
    let (mut g, t) = graph(2);
    prioritise(&mut g, t[1], Some(1));
    assert_eq!(by_priority(&g), vec![t[1], t[0]]);
}

#[test]
fn a_task_below_zero_comes_after_one_with_none() {
    let (mut g, t) = graph(2);
    prioritise(&mut g, t[1], Some(-1));
    assert_eq!(by_priority(&g), vec![t[0], t[1]]);
}

#[test]
fn the_less_below_zero_comes_first_among_those_below_it() {
    let (mut g, t) = graph(3);
    prioritise(&mut g, t[0], Some(-1));
    prioritise(&mut g, t[1], Some(-2));
    prioritise(&mut g, t[2], Some(-3));
    assert_eq!(by_priority(&g), vec![t[0], t[1], t[2]]);
}

#[test]
fn a_larger_own_priority_comes_first() {
    let (mut g, t) = graph(3);
    prioritise(&mut g, t[0], Some(1));
    prioritise(&mut g, t[1], Some(5));
    prioritise(&mut g, t[2], Some(3));
    assert_eq!(by_priority(&g), vec![t[1], t[2], t[0]]);
}

#[test]
fn an_own_priority_counts_before_how_many_wait() {
    let (mut g, t) = graph(3);
    link(&mut g, t[1], Edge::WaitsOn, t[0]);
    prioritise(&mut g, t[2], Some(0));
    assert_eq!(by_priority(&g), vec![t[2], t[0]]);
}

#[test]
fn between_equal_priorities_the_task_more_wait_on_comes_first() {
    let (mut g, t) = graph(5);
    link(&mut g, t[3], Edge::WaitsOn, t[1]);
    link(&mut g, t[4], Edge::WaitsOn, t[3]);
    link(&mut g, t[2], Edge::WaitsOn, t[0]);
    prioritise(&mut g, t[0], Some(2));
    prioritise(&mut g, t[1], Some(2));
    assert_eq!(by_priority(&g), vec![t[1], t[0]]);
}

#[test]
fn between_equal_tasks_the_one_added_earlier_comes_first() {
    let (mut g, t) = graph(3);
    prioritise(&mut g, t[0], Some(4));
    prioritise(&mut g, t[2], Some(4));
    assert_eq!(by_priority(&g), vec![t[0], t[2], t[1]]);
}

#[test]
fn an_ended_task_that_waits_adds_nothing_to_the_order() {
    let (mut g, t) = graph(3);
    link(&mut g, t[2], Edge::WaitsOn, t[1]);
    moves(&mut g, t[2], &[PROMISE, RELEASE]);
    assert_eq!(by_priority(&g), vec![t[0], t[1]]);
}

/// One billed call of `micros` for the task `id`.
fn costs(id: TaskId, micros: u64) -> ModelCall {
    ModelCall {
        at: SystemTime::UNIX_EPOCH,
        caller: Caller::Run {
            run: String::from("card-0"),
            card: Some(id),
            character: None,
        },
        used: ModelUse {
            usage: Usage::one(Priced::Billed(MicroUsd::new(micros))),
            ..ModelUse::default()
        },
        ended: CallEnd::Answered,
    }
}

#[test]
fn a_tasks_cost_counts_its_own_calls_and_those_of_its_parts_at_every_depth() {
    let (mut g, t) = graph(4);
    link(&mut g, t[1], Edge::PartOf, t[0]);
    link(&mut g, t[2], Edge::PartOf, t[1]);
    let calls = [
        costs(t[0], 1),
        costs(t[1], 10),
        costs(t[2], 100),
        costs(t[3], 1000),
    ];

    assert_eq!(
        (
            cost(&g, &calls, t[0]).cost,
            cost(&g, &calls, t[1]).cost,
            cost(&g, &calls, t[0]).requests
        ),
        (MicroUsd::new(111), MicroUsd::new(110), 3)
    );
}

#[test]
fn a_tasks_cost_leaves_out_a_task_it_only_waits_on() {
    let (mut g, t) = graph(2);
    link(&mut g, t[0], Edge::WaitsOn, t[1]);

    assert_eq!(cost(&g, &[costs(t[1], 5)], t[0]), Usage::default());
}

#[test]
fn a_days_total_is_no_tasks_cost() {
    let (g, t) = graph(1);

    assert_eq!(cost(&g, &fold(&[costs(t[0], 5)]), t[0]), Usage::default());
}

/// A task's level, its readiness, and the order of the ready tasks are worked out
/// from the graph as it stands at the question, and never stored beside a task
/// (`TASK-derived`).
#[test]
fn task_derived_level_ready_and_order_follow_the_graph_as_it_stands() {
    let (mut g, t) = graph(2);
    assert_eq!((level(&g, t[1]), ready(&g, t[1])), (Some(0), true));
    assert_eq!(by_priority(&g), vec![t[0], t[1]]);
    link(&mut g, t[1], Edge::PartOf, t[0]);
    assert_eq!(level(&g, t[1]), Some(1));
    link(&mut g, t[1], Edge::WaitsOn, t[0]);
    assert_eq!((ready(&g, t[1]), by_priority(&g)), (false, vec![t[0]]));
}
