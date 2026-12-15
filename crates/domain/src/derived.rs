// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the code works out from the task graph and never stores: a task's
//! level, whether it can start, how many tasks wait on it, the order of
//! work, and what a task cost with its parts.

use std::cmp::Reverse;
use std::collections::HashSet;

use crate::commitment::State;
use crate::graph::{Graph, TaskId};
use crate::usage::{Caller, ModelCall, Usage};

/// How many *part of* edges lead from `id` up to the top: 0 for a task that
/// is part of no other. None when the graph has no such task.
#[must_use]
pub fn level(graph: &Graph, id: TaskId) -> Option<usize> {
    graph.task(id)?;
    let mut count = 0;
    let mut at = id;
    while let Some(up) = graph.larger(at) {
        count += 1;
        at = up;
    }
    Some(count)
}

/// Whether work on `id` can go on: its commitment has not ended, and the
/// commitment of every task it waits on stands at accepted. False when the
/// graph has no such task.
#[must_use]
pub fn ready(graph: &Graph, id: TaskId) -> bool {
    let Some(task) = graph.task(id) else {
        return false;
    };
    !task.commitment().state().is_ended()
        && graph.waits_on(id).into_iter().all(|other| {
            graph
                .task(other)
                .is_some_and(|t| t.commitment().state() == State::Accepted)
        })
}

/// How many tasks wait on `id`, directly or through other tasks, along
/// *waits on* edges only. Each task counts once, however many paths lead
/// from it to `id`. A task whose commitment has ended counts for nothing,
/// though the count still passes through it. 0 when the graph has no such
/// task.
#[must_use]
pub fn waiting(graph: &Graph, id: TaskId) -> usize {
    let mut seen: HashSet<TaskId> = HashSet::new();
    let mut todo = vec![id];
    while let Some(at) = todo.pop() {
        for next in graph.waiting_on(at) {
            if seen.insert(next) {
                todo.push(next);
            }
        }
    }
    seen.into_iter()
        .filter(|&t| {
            graph
                .task(t)
                .is_some_and(|task| !task.commitment().state().is_ended())
        })
        .count()
}

/// What a task cost: the calls made for it and for every task part of it, at
/// any depth. A call folded into its day's total names no task, so it is
/// counted for none.
#[must_use]
pub fn cost(graph: &Graph, calls: &[ModelCall], id: TaskId) -> Usage {
    let mut seen: HashSet<TaskId> = HashSet::new();
    let mut todo = vec![id];
    while let Some(at) = todo.pop() {
        if !seen.insert(at) {
            continue;
        }
        todo.extend(graph.parts(at));
    }
    let mut total = Usage::default();
    for call in calls {
        if matches!(&call.caller, Caller::Run { card: Some(card), .. } if seen.contains(card)) {
            total.add(&call.used.usage);
        }
    }
    total
}

/// How an own priority sorts: zero and above first, the larger before the
/// smaller; then none; then below zero, the less below first. So a person who
/// leaves a task for later puts it after every task that holds a priority,
/// and the next *later* goes after that one (`C-pass-keys`).
fn own_rank(own: Option<i64>) -> (u8, i64) {
    match own {
        Some(at) if at >= 0 => (0, -at),
        Some(at) => (2, -at),
        None => (1, 0),
    }
}

/// The ready tasks, the first to work on first: by own priority
/// ([`own_rank`]), then the task more tasks wait on, then the task added
/// earlier.
#[must_use]
pub fn by_priority(graph: &Graph) -> Vec<TaskId> {
    let mut ids: Vec<TaskId> = graph
        .ids()
        .into_iter()
        .filter(|&t| ready(graph, t))
        .collect();
    ids.sort_by_key(|&t| {
        let own = graph.task(t).and_then(|task| task.own_priority());
        (own_rank(own), Reverse(waiting(graph, t)), t)
    });
    ids
}
