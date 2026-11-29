// SPDX-License-Identifier: LicenseRef-Proprietary
//! The dealer: what matters now, which move is legal, and what waits
//! (`DEAL-*` in `specs/03-service.md`).
//!
//! The order is the ledger's, never a model's. `needs::by_priority` orders the
//! ready cards, `needs::need` says what the person owes, and `cards::actions`
//! says which moves the person may make. The dealer only reads them and says
//! what it found. It writes nothing.

use std::time::SystemTime;

use thread_flow_domain::assignment::{AssignmentState, WaitKind};
use thread_flow_domain::derived::by_priority;
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::needs::{Need, need, needs, shown};
pub use thread_flow_protocol::{
    ATTN_ACCEPT, ATTN_ANSWER, ATTN_BLOCKED, ATTN_COUNTER, ATTN_WAIT_ENDED, ATTN_WAIT_EXPIRED,
};
use thread_flow_protocol::{Action, AdviceRow, AdviceTie, AdviceView, AdviceWait, WaitName};

use crate::cards::{self, Board};

/// The rule id that put a card in the advice.
#[must_use]
pub fn rule_of(need: Need) -> &'static str {
    match need {
        Need::Answer => ATTN_ANSWER,
        Need::Accept => ATTN_ACCEPT,
        Need::Counter => ATTN_COUNTER,
        Need::Wait => ATTN_WAIT_EXPIRED,
    }
}

fn wait_name(kind: WaitKind) -> WaitName {
    match kind {
        WaitKind::Work => WaitName::Work,
        WaitKind::Person => WaitName::Person,
        WaitKind::World => WaitName::World,
    }
}

/// The rule a wait names: a wait that woke into a person's attention, or one
/// that ran past its deadline with nothing left to poll.
fn wait_rule(board: &Board, id: TaskId, now: SystemTime) -> &'static str {
    let Some(wait) = board.assignments.wait(id) else {
        return ATTN_WAIT_EXPIRED;
    };
    if wait.next_check().is_none() && wait.overdue(now) {
        return ATTN_WAIT_EXPIRED;
    }
    ATTN_WAIT_ENDED
}

/// The wait a card holds, as the advice shows it.
fn wait_of(board: &Board, id: TaskId) -> Option<AdviceWait> {
    let wait = board.assignments.wait(id)?;
    Some(AdviceWait {
        on: wait_name(wait.on().kind()),
        what: wait.on().name().to_owned(),
        until: wait.deadline().map(crate::sessions::rfc3339),
    })
}

/// The move the person may make on `id` now, when it is `action`; none when
/// the card does not allow it (`DEAL-moves`).
#[must_use]
pub fn checked_action(board: &Board, id: TaskId, action: Action) -> Option<Action> {
    cards::actions(board, id)
        .contains(&action)
        .then_some(action)
}

/// [`checked_action`] under the name a caller keeps.
#[must_use]
pub fn keep_action(board: &Board, id: TaskId, action: Action) -> Option<Action> {
    checked_action(board, id, action)
}

/// The one move the advice offers for a need: the first legal move in the
/// order the card shows its moves. A wait offers none.
fn move_for(board: &Board, id: TaskId, need: Need) -> Option<Action> {
    if need == Need::Wait {
        return None;
    }
    cards::actions(board, id)
        .into_iter()
        .find(|&action| checked_action(board, id, action).is_some())
}

/// A hand-written advice row, kept only when its move is one the card allows
/// now. A row that names any other action is dropped (`DEAL-moves`).
#[must_use]
pub fn keep(board: &Board, row: AdviceRow) -> Option<AdviceRow> {
    match row.action {
        Some(action) if checked_action(board, TaskId::numbered(row.card), action).is_none() => None,
        _ => Some(row),
    }
}

/// The advice made from hand-written rows, dropping each row whose move the
/// board does not allow. This is the door a model or a test cannot get a move
/// past.
#[must_use]
pub fn from_rows(board: &Board, rows: Vec<AdviceRow>) -> AdviceView {
    AdviceView {
        rows: rows
            .into_iter()
            .filter_map(|row| keep(board, row))
            .collect(),
        sentence: None,
    }
}

/// The same check under the name a refused write uses.
#[must_use]
pub fn sanitize(board: &Board, rows: Vec<AdviceRow>) -> AdviceView {
    from_rows(board, rows)
}

/// [`from_rows`] under the name a proposed advice uses.
#[must_use]
pub fn proposed(board: &Board, rows: Vec<AdviceRow>) -> AdviceView {
    from_rows(board, rows)
}

/// [`from_rows`] under the name a checked advice uses.
#[must_use]
pub fn checked(board: &Board, rows: Vec<AdviceRow>) -> AdviceView {
    from_rows(board, rows)
}

/// [`from_rows`] under the name a filter uses.
#[must_use]
pub fn filter(board: &Board, rows: Vec<AdviceRow>) -> AdviceView {
    from_rows(board, rows)
}

/// What the dealer says about the board now. Every row's move comes from
/// `cards::actions`; every row's order is its place in `by_priority`; every
/// row's tie is the group `needs::shown` gives that place (`DEAL-order`,
/// `DEAL-ties`). Nothing is stored.
#[must_use]
pub fn advice(board: &Board, now: SystemTime) -> AdviceView {
    let graph = &board.graph;
    let priorities = by_priority(graph);
    // Ties are about importance, not about the rules that happen to fire, so
    // every ready card takes part. A card that needs nothing still has its
    // place in the order and its equals.
    let tie_order: Vec<(TaskId, Need)> = priorities
        .iter()
        .map(|&id| {
            let found = need(graph, &board.asked, &board.assignments, now, id);
            (id, found.unwrap_or(Need::Wait))
        })
        .collect();
    let mut proposed = Vec::new();
    for (place, &id) in priorities.iter().enumerate() {
        let Some(task) = graph.task(id) else {
            continue;
        };
        let found = need(graph, &board.asked, &board.assignments, now, id);
        let blocked = board
            .assignments
            .assignment(id)
            .filter(|assignment| assignment.state() == AssignmentState::Blocked);
        let (rule, action, wait) = if let Some(need) = found {
            let action = move_for(board, id, need);
            let wait = if action.is_none() && need == Need::Wait {
                wait_of(board, id)
            } else {
                None
            };
            let rule = if need == Need::Wait {
                wait_rule(board, id, now)
            } else {
                rule_of(need)
            };
            (rule, action, wait)
        } else if let Some(assignment) = blocked {
            let wait = AdviceWait {
                on: WaitName::Work,
                what: assignment.rule().as_str().to_owned(),
                until: None,
            };
            (ATTN_BLOCKED, None, Some(wait))
        } else {
            // The card needs nothing from the person, and it is not blocked.
            // The dealer does not advise on it (DEAL-scope).
            continue;
        };
        let tie = shown(graph, &tie_order, place);
        proposed.push(AdviceRow {
            order: place as u64,
            card: id.number(),
            what: task.what().as_str().to_owned(),
            action,
            rule: rule.to_owned(),
            wait,
            tie: AdviceTie {
                start: tie.start as u64,
                end: tie.end as u64,
            },
        });
    }
    AdviceView {
        rows: proposed,
        sentence: None,
    }
}

/// The needs of the board, as the advice names them, in the order it names
/// them. This is what a test compares with `needs::needs`.
#[must_use]
pub fn ordered(board: &Board, now: SystemTime) -> Vec<(TaskId, Need)> {
    let found = needs(&board.graph, &board.asked, &board.assignments, now);
    let priorities = by_priority(&board.graph);
    let mut ordered = Vec::with_capacity(found.len());
    for id in priorities {
        if let Some((_, need)) = found.iter().find(|(other, _)| *other == id) {
            ordered.push((id, *need));
        }
    }
    ordered
}
