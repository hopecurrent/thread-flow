// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The task graph: its tasks, its two kinds of edge, and the edges it
//! refuses.

use thread_flow_domain::commitment::{Terms, What};
use thread_flow_domain::graph::{BadEdge, Edge, Graph, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen, Task};

fn task(what: &str) -> Task {
    let terms = Terms {
        what: What::new(what).expect("a short what"),
        by: None,
    };
    Task::new(terms, DoneWhen::Person, Doer::Person)
}

fn graph(n: usize) -> (Graph, Vec<TaskId>) {
    let mut g = Graph::new();
    let ids = (0..n).map(|i| g.add(task(&format!("task {i}")))).collect();
    (g, ids)
}

fn unknown(n: usize) -> TaskId {
    graph(n + 1).1[n]
}

#[test]
fn a_new_graph_has_no_task() {
    assert!(Graph::new().ids().is_empty());
}

#[test]
fn an_added_task_is_found_by_its_name() {
    let mut g = Graph::new();
    let a = g.add(task("paint the fence"));
    let b = g.add(task("buy the paint"));
    assert_eq!(g.task(a), Some(&task("paint the fence")));
    assert_eq!(g.task(b), Some(&task("buy the paint")));
}

#[test]
fn each_later_task_has_a_larger_name() {
    let (_, ids) = graph(3);
    assert!(ids[0] < ids[1]);
    assert!(ids[1] < ids[2]);
}

#[test]
fn the_names_come_in_the_order_added() {
    let (g, ids) = graph(3);
    assert_eq!(g.ids(), ids);
}

#[test]
fn a_name_the_graph_does_not_know_finds_no_task() {
    let (mut g, _) = graph(2);
    assert_eq!(g.task(unknown(2)), None);
    assert!(g.task_mut(unknown(2)).is_none());
}

#[test]
fn a_task_changed_through_its_name_stays_changed() {
    let (mut g, ids) = graph(2);
    g.task_mut(ids[1])
        .expect("a task")
        .set_own_priority(Some(5));
    assert_eq!(g.task(ids[1]).map(Task::own_priority), Some(Some(5)));
    assert_eq!(g.task(ids[0]).map(Task::own_priority), Some(None));
}

#[test]
fn a_part_of_edge_runs_from_the_smaller_task_to_the_larger() {
    let (mut g, ids) = graph(3);
    assert_eq!(g.link(ids[1], Edge::PartOf, ids[0]), Ok(()));
    assert_eq!(g.link(ids[2], Edge::PartOf, ids[0]), Ok(()));
    assert_eq!(g.larger(ids[1]), Some(ids[0]));
    assert_eq!(g.larger(ids[0]), None);
    assert_eq!(g.parts(ids[0]), vec![ids[1], ids[2]]);
    assert!(g.parts(ids[1]).is_empty());
}

#[test]
fn the_parts_come_in_the_order_linked() {
    let (mut g, ids) = graph(3);
    g.link(ids[2], Edge::PartOf, ids[0]).expect("an edge");
    g.link(ids[1], Edge::PartOf, ids[0]).expect("an edge");
    assert_eq!(g.parts(ids[0]), vec![ids[2], ids[1]]);
}

#[test]
fn a_waits_on_edge_runs_from_the_task_that_needs_a_result() {
    let (mut g, ids) = graph(3);
    assert_eq!(g.link(ids[0], Edge::WaitsOn, ids[2]), Ok(()));
    assert_eq!(g.link(ids[0], Edge::WaitsOn, ids[1]), Ok(()));
    assert_eq!(g.waits_on(ids[0]), vec![ids[2], ids[1]]);
    assert!(g.waits_on(ids[1]).is_empty());
    assert_eq!(g.waiting_on(ids[1]), vec![ids[0]]);
    assert!(g.waiting_on(ids[0]).is_empty());
}

#[test]
fn the_waiting_tasks_come_in_the_order_linked() {
    let (mut g, ids) = graph(3);
    g.link(ids[2], Edge::WaitsOn, ids[0]).expect("an edge");
    g.link(ids[1], Edge::WaitsOn, ids[0]).expect("an edge");
    assert_eq!(g.waiting_on(ids[0]), vec![ids[2], ids[1]]);
}

#[test]
fn only_the_tasks_that_wait_directly_are_waiting() {
    let (mut g, ids) = graph(3);
    g.link(ids[0], Edge::WaitsOn, ids[1]).expect("an edge");
    g.link(ids[1], Edge::WaitsOn, ids[2]).expect("an edge");
    assert_eq!(g.waiting_on(ids[2]), vec![ids[1]]);
}

#[test]
fn an_edge_of_each_kind_is_kept_apart() {
    let (mut g, ids) = graph(2);
    g.link(ids[0], Edge::WaitsOn, ids[1]).expect("an edge");
    assert_eq!(g.link(ids[0], Edge::PartOf, ids[1]), Ok(()));
    assert_eq!(g.larger(ids[0]), Some(ids[1]));
    assert_eq!(g.waits_on(ids[0]), vec![ids[1]]);
    assert!(g.waits_on(ids[1]).is_empty());
    assert!(g.parts(ids[0]).is_empty());
}

/// A link whose task the graph does not know is refused before any other reason
/// (`TASK-links-refused`).
#[test]
fn an_edge_from_an_unknown_task_is_refused() {
    let (mut g, ids) = graph(2);
    let x = unknown(2);
    assert_eq!(g.link(x, Edge::WaitsOn, ids[0]), Err(BadEdge::Unknown(x)));
    assert_eq!(g.link(x, Edge::PartOf, ids[0]), Err(BadEdge::Unknown(x)));
    assert!(g.waiting_on(ids[0]).is_empty());
    assert!(g.parts(ids[0]).is_empty());
}

#[test]
fn an_edge_to_an_unknown_task_is_refused() {
    let (mut g, ids) = graph(2);
    let x = unknown(2);
    assert_eq!(g.link(ids[0], Edge::WaitsOn, x), Err(BadEdge::Unknown(x)));
    assert_eq!(g.link(ids[0], Edge::PartOf, x), Err(BadEdge::Unknown(x)));
    assert!(g.waits_on(ids[0]).is_empty());
    assert_eq!(g.larger(ids[0]), None);
}

#[test]
fn an_unknown_start_is_named_before_an_unknown_end() {
    let (mut g, _) = graph(1);
    let (_, big) = graph(3);
    assert_eq!(
        g.link(big[2], Edge::WaitsOn, big[1]),
        Err(BadEdge::Unknown(big[2]))
    );
    assert_eq!(
        g.link(big[1], Edge::WaitsOn, big[1]),
        Err(BadEdge::Unknown(big[1]))
    );
}

/// A link from a task to itself is refused (`TASK-links-refused`).
#[test]
fn an_edge_from_a_task_to_itself_is_refused() {
    let (mut g, ids) = graph(1);
    assert_eq!(g.link(ids[0], Edge::WaitsOn, ids[0]), Err(BadEdge::Itself));
    assert_eq!(g.link(ids[0], Edge::PartOf, ids[0]), Err(BadEdge::Itself));
    assert!(g.waits_on(ids[0]).is_empty());
    assert_eq!(g.larger(ids[0]), None);
}

/// A link the graph already has, of that kind, is refused (`TASK-links-refused`).
#[test]
fn an_edge_the_graph_already_has_is_refused() {
    let (mut g, ids) = graph(2);
    g.link(ids[0], Edge::WaitsOn, ids[1]).expect("an edge");
    assert_eq!(g.link(ids[0], Edge::WaitsOn, ids[1]), Err(BadEdge::Twice));
    assert_eq!(g.waits_on(ids[0]), vec![ids[1]]);
    assert_eq!(g.waiting_on(ids[1]), vec![ids[0]]);
}

#[test]
fn a_part_of_edge_given_twice_is_refused_as_twice() {
    let (mut g, ids) = graph(2);
    g.link(ids[1], Edge::PartOf, ids[0]).expect("an edge");
    assert_eq!(g.link(ids[1], Edge::PartOf, ids[0]), Err(BadEdge::Twice));
    assert_eq!(g.parts(ids[0]), vec![ids[1]]);
}

/// A second *part of* link is refused, and the first larger task stands
/// (`TASK-links-refused`).
#[test]
fn a_task_already_part_of_a_larger_one_is_refused_a_second() {
    let (mut g, ids) = graph(3);
    g.link(ids[2], Edge::PartOf, ids[0]).expect("an edge");
    assert_eq!(
        g.link(ids[2], Edge::PartOf, ids[1]),
        Err(BadEdge::SecondLarger)
    );
    assert_eq!(g.larger(ids[2]), Some(ids[0]));
    assert!(g.parts(ids[1]).is_empty());
}

#[test]
fn an_edge_back_along_one_edge_is_a_cycle() {
    let (mut g, ids) = graph(2);
    g.link(ids[0], Edge::WaitsOn, ids[1]).expect("an edge");
    assert_eq!(g.link(ids[1], Edge::WaitsOn, ids[0]), Err(BadEdge::Cycle));
    assert!(g.waits_on(ids[1]).is_empty());
    assert!(g.waiting_on(ids[0]).is_empty());
}

/// A link that would close a cycle is refused (`TASK-links-refused`).
#[test]
fn an_edge_closing_a_longer_path_is_a_cycle() {
    let (mut g, ids) = graph(4);
    g.link(ids[0], Edge::PartOf, ids[1]).expect("an edge");
    g.link(ids[1], Edge::PartOf, ids[2]).expect("an edge");
    g.link(ids[2], Edge::PartOf, ids[3]).expect("an edge");
    assert_eq!(g.link(ids[3], Edge::PartOf, ids[0]), Err(BadEdge::Cycle));
    assert_eq!(g.larger(ids[3]), None);
    assert!(g.parts(ids[0]).is_empty());
}

#[test]
fn edges_of_both_kinds_count_together_for_a_cycle() {
    let (mut g, ids) = graph(3);
    g.link(ids[0], Edge::PartOf, ids[1]).expect("an edge");
    g.link(ids[1], Edge::WaitsOn, ids[2]).expect("an edge");
    assert_eq!(g.link(ids[2], Edge::WaitsOn, ids[0]), Err(BadEdge::Cycle));
    assert_eq!(g.link(ids[2], Edge::PartOf, ids[0]), Err(BadEdge::Cycle));
    assert!(g.waits_on(ids[2]).is_empty());
    assert_eq!(g.larger(ids[2]), None);
}

#[test]
fn edges_meeting_without_a_cycle_are_taken() {
    let (mut g, ids) = graph(4);
    g.link(ids[0], Edge::WaitsOn, ids[1]).expect("an edge");
    g.link(ids[0], Edge::WaitsOn, ids[2]).expect("an edge");
    g.link(ids[1], Edge::WaitsOn, ids[3]).expect("an edge");
    assert_eq!(g.link(ids[2], Edge::WaitsOn, ids[3]), Ok(()));
    assert_eq!(g.link(ids[2], Edge::PartOf, ids[1]), Ok(()));
}

/// The reasons of `TASK-links-refused` are tried in the order the id gives, so a
/// second larger task is named before a cycle.
#[test]
fn a_second_larger_is_named_before_a_cycle() {
    let (mut g, ids) = graph(3);
    g.link(ids[0], Edge::PartOf, ids[1]).expect("an edge");
    g.link(ids[2], Edge::WaitsOn, ids[0]).expect("an edge");
    assert_eq!(
        g.link(ids[0], Edge::PartOf, ids[2]),
        Err(BadEdge::SecondLarger)
    );
}

#[test]
fn the_first_task_added_has_number_0_and_each_later_one_more() {
    let (_, ids) = graph(3);
    let numbers: Vec<u64> = ids.iter().map(|id| id.number()).collect();
    assert_eq!(numbers, vec![0, 1, 2]);
}

#[test]
fn numbered_gives_back_the_name_of_that_number() {
    let (g, ids) = graph(3);
    ids.iter().for_each(|id| {
        assert_eq!(TaskId::numbered(id.number()), *id);
    });
    let two = g.task(TaskId::numbered(2)).expect("a task");
    assert_eq!(two.what().as_str(), "task 2");
}

#[test]
fn numbered_of_a_number_the_graph_has_no_task_for_names_no_task() {
    let (g, _) = graph(2);
    assert!(g.task(TaskId::numbered(2)).is_none());
    assert!(g.task(TaskId::numbered(u64::MAX)).is_none());
    assert_eq!(TaskId::numbered(u64::MAX).number(), u64::MAX);
}
