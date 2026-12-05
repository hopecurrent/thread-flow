// SPDX-License-Identifier: LicenseRef-Proprietary
//! What wants the person now, derived from the board (`ATTN-*` in
//! `specs/03-service.md`). The set is a pure function of the graph, the
//! assignment ledger, the clock, and the repository's patience. No model
//! takes part, and nothing is stored.
//!
//! Each entry names the rule that put it there and the version of the entry
//! that did, so a wrapper can tell an entry it already showed from one that
//! just arrived.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use thread_flow_domain::assignment::{AssignmentState, WaitKind};
use thread_flow_domain::entry::Change;
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::needs::need;
use thread_flow_domain::task::Doer;
use thread_flow_protocol::{
    ATTN_ACCEPT, ATTN_ACTION, ATTN_ANSWER, ATTN_BLOCKED, ATTN_COUNTER, ATTN_FAILED, ATTN_QUESTION,
    ATTN_STUCK, ATTN_WAIT_ENDED, ATTN_WAIT_EXPIRED, AttentionKind, Proposal, RunState, StateName,
};

use crate::cards::{self, Board};

/// How long a card may wait when its repository names no patience. A day is
/// long enough that ordinary work is quiet, and short enough that a wait no
/// one can end comes back to the person.
pub const PATIENCE_DEFAULT: Duration = Duration::from_secs(24 * 60 * 60);

/// The version of the entry that put an entry in the set: the entry's time and
/// its place in the store, so two entries written in the same second are not
/// one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    /// The entry's time.
    pub at: SystemTime,
    /// Its place in the store, counted from 0.
    pub place: usize,
}

impl Version {
    /// The version before any entry.
    #[must_use]
    pub fn none() -> Version {
        Version {
            at: UNIX_EPOCH,
            place: 0,
        }
    }
}

/// One rule that fired for one card, with the version that made it fire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The card.
    pub card: TaskId,
    /// The `ATTN-*` rule id.
    pub rule: &'static str,
    /// What kind of thing wants the person.
    pub kind: AttentionKind,
    /// The entry's version.
    pub version: Version,
    /// A reason or question the person reads, when the rule gives one.
    pub summary: Option<String>,
}

/// Whether an entry is about `card`.
fn about(change: &Change, card: u64) -> bool {
    match change {
        Change::Add { .. } | Change::Draft { .. } => false,
        // A retraction names an entry, and which card that entry was about is
        // the log's to say, not this change's.
        Change::Retract { .. } => false,
        Change::Link { from, to, .. } => from.number() == card || to.number() == card,
        Change::Practice { task, .. }
        | Change::Retitle { task, .. }
        | Change::Scripts { task, .. }
        | Change::Drop { task }
        | Change::Needs { task, .. }
        | Change::Brief { task, .. }
        | Change::Use { task, .. }
        | Change::Spend { task, .. }
        | Change::GiveTo { task, .. }
        | Change::SortAs { task, .. }
        | Change::OwnPriority { task, .. }
        | Change::Lapse { task }
        | Change::ReportDone { task, .. }
        | Change::Counter { task, .. }
        | Change::Make { task, .. }
        | Change::Gate { card: task, .. }
        | Change::Merge { card: task, .. } => task.number() == card,
        Change::Assign { card: at, .. }
        | Change::Block { card: at, .. }
        | Change::Claim { card: at, .. }
        | Change::Wait { card: at, .. }
        | Change::Wake { card: at, .. }
        | Change::Finish { card: at }
        | Change::Fail { card: at }
        | Change::Release { card: at } => at.number() == card,
    }
}

/// The version of the newest entry for which `mine` holds, counting an add
/// and a draft by the card number they made.
fn newest(board: &Board, card: TaskId, mine: &dyn Fn(&Change) -> bool) -> Version {
    let mut made = 0_u64;
    let mut found = Version::none();
    for (place, entry) in board.entries.iter().enumerate() {
        let is_mine = match &entry.change {
            Change::Add { .. } | Change::Draft { .. } => {
                let number = made;
                made = made.saturating_add(1);
                number == card.number()
            }
            change => mine(change),
        };
        if is_mine {
            found = Version {
                at: entry.at,
                place,
            };
        }
    }
    found
}

/// The version of the newest entry about `card`, and the entry before any
/// when there is none.
#[must_use]
pub fn version(board: &Board, card: TaskId) -> Version {
    newest(board, card, &|change| about(change, card.number()))
}

/// The version of the newest entry that made the card wait or woke it.
fn wait_version(board: &Board, card: TaskId) -> Version {
    newest(board, card, &|change| {
        matches!(
            change,
            Change::Claim { .. }
                | Change::Wait { .. }
                | Change::Wake { .. }
                | Change::Finish { .. }
                | Change::Fail { .. }
                | Change::Release { .. }
                | Change::Assign { .. }
                | Change::Block { .. }
        )
    })
}

/// The newest gate entry for `card`, and whether it ended red.
fn gate_red(board: &Board, card: TaskId) -> Option<Version> {
    board
        .entries
        .iter()
        .enumerate()
        .rev()
        .find_map(|(place, entry)| match &entry.change {
            Change::Gate {
                card: about,
                outcome,
                ..
            } if about == &card => (!outcome.is_green()).then_some(Version {
                at: entry.at,
                place,
            }),
            _ => None,
        })
}

/// Whether the card's gate is red and the card has not ended, so the person
/// is the one who decides what happens to the work.
fn gate_blocked(board: &Board, card: TaskId) -> Option<Version> {
    let assignment = board.assignments.assignment(card)?;
    if assignment.state().is_ended() {
        return None;
    }
    gate_red(board, card)
}

/// The patience a card's repository gives it, or [`PATIENCE_DEFAULT`].
fn patience_of(card: TaskId, patience: &dyn Fn(TaskId) -> Option<Duration>) -> Duration {
    patience(card).unwrap_or(PATIENCE_DEFAULT)
}

/// Whether a wait has sat longer than its repository allows.
fn stuck(wait: &thread_flow_domain::assignment::Wait, now: SystemTime, allowed: Duration) -> bool {
    now.duration_since(wait.since())
        .ok()
        .is_some_and(|since| since > allowed)
}

/// Every rule that fires, with its version, in card order. The rows are sorted
/// later, by kind and by what answering them frees.
#[must_use]
pub fn entries(
    board: &Board,
    run: &dyn Fn(TaskId) -> RunState,
    asks: &dyn Fn(u64) -> Vec<Proposal>,
    asked: &dyn Fn(u64) -> Option<String>,
    failed: &dyn Fn(u64) -> Option<String>,
    now: SystemTime,
    patience: &dyn Fn(TaskId) -> Option<Duration>,
) -> Vec<Entry> {
    let mut found = Vec::new();
    for id in board.graph.ids() {
        let Some(task) = board.graph.task(id) else {
            continue;
        };
        let made = version(board, id);
        if task.commitment().state().is_ended() {
            if let Some(text) = failed(id.number()) {
                found.push(Entry {
                    card: id,
                    rule: ATTN_FAILED,
                    kind: AttentionKind::Failed,
                    version: made,
                    summary: Some(text),
                });
            }
            continue;
        }
        if let Some(question) = asked(id.number()) {
            found.push(Entry {
                card: id,
                rule: ATTN_QUESTION,
                kind: AttentionKind::Question,
                version: made,
                summary: Some(question),
            });
        }
        if run(id) == RunState::Asks {
            for ask in asks(id.number()) {
                found.push(Entry {
                    card: id,
                    rule: ATTN_ACTION,
                    kind: AttentionKind::YesToAction,
                    version: made,
                    summary: Some(ask.summary),
                });
            }
            continue;
        }
        let waiting = board.assignments.wait(id);
        let wait_made = wait_version(board, id);
        let mut wait_handled = false;
        if let Some(wait) = waiting {
            let allowed = patience_of(id, patience);
            if stuck(wait, now, allowed) {
                found.push(Entry {
                    card: id,
                    rule: ATTN_STUCK,
                    kind: AttentionKind::Stuck,
                    version: wait_made,
                    summary: Some(format!(
                        "waited since {}",
                        crate::sessions::rfc3339(wait.since())
                    )),
                });
            }
            if wait.next_check().is_none() && wait.overdue(now) {
                wait_handled = true;
                found.push(Entry {
                    card: id,
                    rule: ATTN_WAIT_EXPIRED,
                    kind: AttentionKind::Wait,
                    version: wait_made,
                    summary: Some(wait.on().name().to_owned()),
                });
            } else if wait.on().kind() == WaitKind::Person {
                wait_handled = true;
                found.push(Entry {
                    card: id,
                    rule: ATTN_WAIT_ENDED,
                    kind: AttentionKind::Wait,
                    version: wait_made,
                    summary: Some(wait.on().name().to_owned()),
                });
            }
        }
        let blocked = board
            .assignments
            .assignment(id)
            .filter(|assignment| assignment.state() == AssignmentState::Blocked);
        if let Some(assignment) = blocked {
            found.push(Entry {
                card: id,
                rule: ATTN_BLOCKED,
                kind: AttentionKind::Blocked,
                version: made,
                summary: Some(assignment.rule().as_str().to_owned()),
            });
        } else if let Some(gate) = gate_blocked(board, id) {
            let log = board
                .entries
                .iter()
                .rev()
                .find_map(|entry| match &entry.change {
                    Change::Gate {
                        card: about,
                        log_tail,
                        ..
                    } if about == &id => Some(log_tail.clone()),
                    _ => None,
                });
            found.push(Entry {
                card: id,
                rule: ATTN_BLOCKED,
                kind: AttentionKind::Blocked,
                version: gate,
                summary: log,
            });
        }
        let Some(need) = need(&board.graph, &board.asked, &board.assignments, now, id) else {
            continue;
        };
        let (rule, kind) = match need {
            thread_flow_domain::needs::Need::Answer => (ATTN_ANSWER, AttentionKind::DoTheWork),
            thread_flow_domain::needs::Need::Accept => (ATTN_ACCEPT, AttentionKind::YesToWork),
            thread_flow_domain::needs::Need::Counter => (ATTN_COUNTER, AttentionKind::YesToTerms),
            thread_flow_domain::needs::Need::Wait => (ATTN_WAIT_ENDED, AttentionKind::Wait),
        };
        if need == thread_flow_domain::needs::Need::Wait && wait_handled {
            continue;
        }
        found.push(Entry {
            card: id,
            rule,
            kind,
            version: made,
            summary: None,
        });
    }
    found
}

/// The rule a reason is shown for, or the card's rule when it names none.
/// This is the one place a caller turns a rule id into a row.
#[must_use]
pub fn kind_of(rule: &str) -> AttentionKind {
    match rule {
        ATTN_ANSWER => AttentionKind::DoTheWork,
        ATTN_ACCEPT => AttentionKind::YesToWork,
        ATTN_COUNTER => AttentionKind::YesToTerms,
        ATTN_WAIT_ENDED | ATTN_WAIT_EXPIRED => AttentionKind::Wait,
        ATTN_BLOCKED => AttentionKind::Blocked,
        ATTN_STUCK => AttentionKind::Stuck,
        ATTN_QUESTION => AttentionKind::Question,
        ATTN_ACTION => AttentionKind::YesToAction,
        _ => AttentionKind::Failed,
    }
}

/// The state a card stands in, when a test needs the protocol's word for it.
#[must_use]
pub fn state_name(board: &Board, card: TaskId) -> Option<StateName> {
    board
        .graph
        .task(card)
        .map(|task| cards::state_name(task.commitment().state()))
}

/// Whether the card is the person's own work, as the status section names it.
#[must_use]
pub fn is_the_persons(board: &Board, card: TaskId) -> bool {
    board
        .graph
        .task(card)
        .is_some_and(|task| task.doer() == &Doer::Person)
}
