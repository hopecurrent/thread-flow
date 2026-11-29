// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the work needs from the person: the tasks whose next move is the
//! person's, in the order to deal with them, and which of them are equally
//! important.

use std::ops::Range;
use std::time::SystemTime;

use crate::assignment::AssignmentLedger;
use crate::commitment::State;
pub use crate::derived::by_priority;
use crate::derived::{ready, waiting};
use crate::entry::{Change, Entry, Writer};
use crate::graph::{Graph, TaskId};
use crate::task::{Doer, DoneWhen};

/// What the person owes a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Need {
    /// The person does the task, so the person owes its answer.
    Answer,
    /// The doer reported the task done, and the person's yes checks it.
    Accept,
    /// The person asked for the task, and the doer offered other terms.
    Counter,
    /// The card waits in a way the person should hear about: on a person, or
    /// past its deadline (`ASG-wait`). A wait on work is not the person's.
    Wait,
}

/// Who asked for each task: the writers of the entries whose change is
/// [`crate::entry::Change::Add`], in the entries' order. The writer at place
/// `n` asked for the task whose number is `n`. Entries of every other kind
/// add nothing to the list.
#[must_use]
pub fn asked(entries: &[Entry]) -> Vec<Writer> {
    entries
        .iter()
        .filter(|e| matches!(e.change, Change::Add { .. } | Change::Draft { .. }))
        .map(|e| e.writer.clone())
        .collect()
}

/// What the task `id` needs from the person, or `None` when it needs
/// nothing.
///
/// A task needs nothing when the graph has no such task, or when
/// [`crate::derived::ready`] says it cannot go on. Otherwise, when its
/// assignment waits in a way the person should hear about, it needs
/// [`Need::Wait`]. Otherwise its commitment's state decides:
///
/// - requested or promised, and its doer is the person: [`Need::Answer`];
/// - reported done, its result is checked by the person's yes
///   ([`crate::task::DoneWhen::Person`]), and its doer is not the person:
///   [`Need::Accept`]. A task the person did is never the person's to
///   accept: its report, such as the answer to a question, goes to whoever
///   asked for it;
/// - countered, and the person asked for it: [`Need::Counter`]. The person
///   asked for it when `asked` holds [`Writer::Person`] at the place of the
///   task's number. A task whose number has no place in `asked` was not
///   asked for by the person.
///
/// Any other case needs nothing.
#[must_use]
pub fn need(
    graph: &Graph,
    asked: &[Writer],
    assignments: &AssignmentLedger,
    now: SystemTime,
    id: TaskId,
) -> Option<Need> {
    let task = graph.task(id)?;
    if !ready(graph, id) {
        return None;
    }
    if assignments.attention(id, now) {
        return Some(Need::Wait);
    }
    let asker = usize::try_from(id.number())
        .ok()
        .and_then(|at| asked.get(at));
    match task.commitment().state() {
        State::Requested | State::Promised if task.doer() == &Doer::Person => Some(Need::Answer),
        State::ReportedDone
            if task.done_when() == DoneWhen::Person && task.doer() != &Doer::Person =>
        {
            Some(Need::Accept)
        }
        State::Countered if asker == Some(&Writer::Person) => Some(Need::Counter),
        _ => None,
    }
}

/// Every task that needs the person, each with its need, the first to deal
/// with first: the order of [`crate::derived::by_priority`].
#[must_use]
pub fn needs(
    graph: &Graph,
    asked: &[Writer],
    assignments: &AssignmentLedger,
    now: SystemTime,
) -> Vec<(TaskId, Need)> {
    by_priority(graph)
        .into_iter()
        .filter_map(|id| need(graph, asked, assignments, now, id).map(|n| (id, n)))
        .collect()
}

/// Whether two tasks are equally important: the graph has both, they have
/// the same own priority (none equals none), and
/// [`crate::derived::waiting`] gives the same count for both. A task the
/// graph has is equally important with itself.
#[must_use]
pub fn tied(graph: &Graph, a: TaskId, b: TaskId) -> bool {
    match (graph.task(a), graph.task(b)) {
        (Some(x), Some(y)) => {
            x.own_priority() == y.own_priority() && waiting(graph, a) == waiting(graph, b)
        }
        _ => false,
    }
}

/// The largest count of tasks that share the main view.
pub const SHOWN_MOST: usize = 4;

/// The places in `needs` that share the main view with the place `at`.
///
/// When `at` is not a place in `needs`, the range is `0..0`. Otherwise take
/// the run: the longest stretch of neighbouring places that holds `at` and
/// whose tasks are all [`tied`] with the task at `at`. The place `at`
/// itself always belongs to the run. Cut the run into
/// groups of [`SHOWN_MOST`] places from its start, the last group smaller
/// when the run does not divide. The range is the group that holds `at`.
#[must_use]
pub fn shown(graph: &Graph, needs: &[(TaskId, Need)], at: usize) -> Range<usize> {
    let Some(&(reference, _)) = needs.get(at) else {
        return 0..0;
    };
    let is_tied = |place: usize| tied(graph, needs[place].0, reference);
    let low = (0..at).rev().find(|&p| !is_tied(p)).map_or(0, |p| p + 1);
    let high = (at..needs.len())
        .find(|&p| !is_tied(p))
        .unwrap_or(needs.len());
    let start = low + (at - low) / SHOWN_MOST * SHOWN_MOST;
    let end = (start + SHOWN_MOST).min(high);
    start..end
}
