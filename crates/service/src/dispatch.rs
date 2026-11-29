// SPDX-License-Identifier: LicenseRef-Proprietary
//! Dispatch: filling a doer that is nobody, and saying why (`DSP-*` in
//! `specs/06-resources.md` and `specs/03-service.md`, ADR 0012).
//!
//! Dispatch never replaces a name a card carries (`CAST-doer`, `DSP-invariants`).
//! It offers a claim; it does not take one. A card nothing can do is blocked
//! with the unmet need named, so the person's own list can say what cannot be
//! funneled away automatically.

use std::time::SystemTime;

use thread_flow_domain::assignment::{Assignment, AssignmentState, Reason, Role, Rule};
use thread_flow_domain::commitment::State;
use thread_flow_domain::entry::{Change, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::{Doer, Task};
use thread_flow_ports::{DoerInfo, Store};
use thread_flow_protocol::{
    AttentionView, BlockedCard, ErrorKind, Failed, FilteredDoer, RosterCard, RosterChoice,
    RosterDoer, RosterView, Who, failed,
};

use crate::cards::Board;
use crate::doers::{self, Record};
pub use crate::doers::{PRESETS, Strategy, Weights};

/// The rule a blocked assignment carries when the cast is empty.
pub const RULE_NO_DOER: &str = "DSP-blocked: no doer is known";

/// What dispatch decided for one card: who takes it, or why nobody can.
#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    /// The card.
    pub card: TaskId,
    /// The doer chosen, or none when no candidate met the needs.
    pub chosen: Option<DoerInfo>,
    /// The reason, as the assignment's rule will hold it.
    pub reason: String,
    /// The other candidates that passed, best first.
    pub others: Vec<DoerInfo>,
    /// The doers that did not pass, each with the first need it missed.
    pub filtered: Vec<doers::Filtered>,
}

impl Decision {
    /// Whether the decision fills a doer.
    #[must_use]
    pub fn fills(&self) -> bool {
        self.chosen.is_some()
    }
}

fn not_dispatched(why: &str) -> Failed {
    failed(ErrorKind::Refused, why)
}

fn broken(text: &str) -> Failed {
    failed(ErrorKind::BrokenStore, text)
}

/// Whether a card stands where `TASK-hand-over` lets its doer change. A card
/// that names a doer is never one of these, because dispatch checks the doer
/// first (`DSP-invariants`).
#[must_use]
pub fn may_fill(task: &Task) -> bool {
    task.doer() == &Doer::Nobody
        && matches!(
            task.commitment().state(),
            State::Draft | State::Requested | State::Declined | State::Released | State::Lapsed
        )
}

fn needs_of(task: &Task) -> Vec<String> {
    task.needs().to_vec()
}

/// The pure decision for one card: the cast, the record, and the strategy
/// choose; the card supplies its needs. No model call, no clock (`DSP-pure`).
///
/// # Errors
///
/// [`ErrorKind::Refused`] when `balanced` is chosen without its weights.
pub fn decide(
    card: TaskId,
    task: &Task,
    cast: &[DoerInfo],
    record: &Record,
    strategy: Strategy,
    weights: Option<Weights>,
) -> Result<Decision, Failed> {
    let found = doers::choose_with(&needs_of(task), cast, record, strategy, weights)
        .map_err(|bad| not_dispatched(&bad.to_string()))?;
    Ok(Decision {
        card,
        chosen: found.chosen,
        reason: found.reason,
        others: found.others,
        filtered: found.filtered,
    })
}

/// Whether a round has any card to look at: one whose doer is nobody, in a
/// state a hand-over allows, with no live assignment. A round with nothing to
/// look at reads no clock.
#[must_use]
pub fn pending(board: &Board, drafts: bool) -> bool {
    board.graph.ids().into_iter().any(|id| {
        board.graph.task(id).is_some_and(|task| {
            may_fill(task)
                && (drafts || task.commitment().state() != State::Draft)
                && !board
                    .assignments
                    .assignment(id)
                    .is_some_and(|assignment| assignment.state().is_live())
        })
    })
}

/// The changes one dispatch round makes. It looks only at cards whose doer is
/// nobody and that stand where a hand-over is allowed. A card that already
/// names a doer is absent, byte for byte.
///
/// # Errors
///
/// [`ErrorKind::Refused`] when `balanced` is chosen without its weights;
/// [`ErrorKind::BadText`] when a reason cannot be kept as a rule.
pub fn changes(
    board: &Board,
    cast: &[DoerInfo],
    strategy: Strategy,
    weights: Option<Weights>,
    at: SystemTime,
) -> Result<Vec<Change>, Failed> {
    changes_for(board, cast, strategy, weights, at, true)
}

/// The changes a round makes for cards that are no longer being drafted. The
/// core uses this after an intent: a draft stays the card maker's until the
/// person agrees it.
///
/// # Errors
///
/// As [`changes`].
pub fn changes_settled(
    board: &Board,
    cast: &[DoerInfo],
    strategy: Strategy,
    weights: Option<Weights>,
    at: SystemTime,
) -> Result<Vec<Change>, Failed> {
    changes_for(board, cast, strategy, weights, at, false)
}

fn changes_for(
    board: &Board,
    cast: &[DoerInfo],
    strategy: Strategy,
    weights: Option<Weights>,
    at: SystemTime,
    drafts: bool,
) -> Result<Vec<Change>, Failed> {
    let mut record = Record::from_graph(&board.graph);
    let mut changes = Vec::new();
    for id in board.graph.ids() {
        let Some(task) = board.graph.task(id) else {
            continue;
        };
        if !may_fill(task) || (!drafts && task.commitment().state() == State::Draft) {
            continue;
        }
        let before = board.assignments.assignment(id);
        if before.is_some_and(|assignment| assignment.state().is_live()) {
            continue;
        }
        let decision = decide(id, task, cast, &record, strategy, weights)?;
        let rule = Rule::new(decision.reason.clone())
            .map_err(|bad| failed(ErrorKind::BadText, &bad.to_string()))?;
        match decision.chosen {
            Some(chosen) => {
                let doer = chosen.who.task_doer();
                // A blocked card whose reason has not changed is left as it
                // stands, so a dispatch round writes nothing twice.
                if before.is_some_and(|assignment| {
                    assignment.state() == AssignmentState::Blocked
                        && assignment.rule().as_str() == rule.as_str()
                }) {
                    continue;
                }
                record.add(&chosen.who, true, false);
                changes.push(Change::GiveTo {
                    task: id,
                    doer: doer.clone(),
                });
                changes.push(Change::Assign {
                    card: id,
                    doer,
                    role: Role::Doer,
                    rule,
                });
            }
            None => {
                if before.is_some_and(|assignment| {
                    assignment.state() == AssignmentState::Blocked
                        && assignment.rule().as_str() == rule.as_str()
                }) {
                    continue;
                }
                changes.push(Change::Block { card: id, rule });
            }
        }
    }
    // Every change applies to a copy before anything is written, so a round
    // that cannot stand writes nothing.
    let mut graph = board.graph.clone();
    let mut ledger = board.assignments.clone();
    for change in &changes {
        thread_flow_domain::entry::apply(&mut graph, change)
            .map_err(|why| not_dispatched(&format!("{why:?}")))?;
        ledger
            .apply(change, at)
            .map_err(|why| not_dispatched(&why.to_string()))?;
    }
    Ok(changes)
}

/// One dispatch round: compute the changes, write them as the person's
/// dispatcher, and give back what was decided. The board is left as the store
/// now stands. A card that names a doer is never changed.
///
/// # Errors
///
/// [`ErrorKind::Refused`] when a decision cannot be made; [`ErrorKind::BadText`]
/// when a reason cannot be kept; [`ErrorKind::BrokenStore`] when the store
/// refuses an entry.
pub fn run(
    store: &mut dyn Store,
    board: &mut Board,
    cast: &[DoerInfo],
    strategy: Strategy,
    weights: Option<Weights>,
    at: SystemTime,
) -> Result<Vec<Decision>, Failed> {
    run_for(store, board, cast, strategy, weights, at, true)
}

/// One dispatch round, under the name of the part. It is [`run`].
///
/// # Errors
///
/// As [`run`].
pub fn dispatch(
    store: &mut dyn Store,
    board: &mut Board,
    cast: &[DoerInfo],
    strategy: Strategy,
    weights: Option<Weights>,
    at: SystemTime,
) -> Result<Vec<Decision>, Failed> {
    run(store, board, cast, strategy, weights, at)
}

/// A round for cards that are no longer being drafted. A draft stays the card
/// maker's until the person agrees it.
///
/// # Errors
///
/// As [`run`].
pub fn run_settled(
    store: &mut dyn Store,
    board: &mut Board,
    cast: &[DoerInfo],
    strategy: Strategy,
    weights: Option<Weights>,
    at: SystemTime,
) -> Result<Vec<Decision>, Failed> {
    run_for(store, board, cast, strategy, weights, at, false)
}

fn run_for(
    store: &mut dyn Store,
    board: &mut Board,
    cast: &[DoerInfo],
    strategy: Strategy,
    weights: Option<Weights>,
    at: SystemTime,
    drafts: bool,
) -> Result<Vec<Decision>, Failed> {
    let mut record = Record::from_graph(&board.graph);
    let mut decisions = Vec::new();
    let changes = changes_for(board, cast, strategy, weights, at, drafts)?;
    for change in changes {
        let decision = match &change {
            Change::GiveTo { task, .. } => {
                let task_ref = board
                    .graph
                    .task(*task)
                    .ok_or_else(|| failed(ErrorKind::NoSuchCard, &task.number().to_string()))?;
                Some(decide(*task, task_ref, cast, &record, strategy, weights)?)
            }
            Change::Block { card, rule } => Some(Decision {
                card: *card,
                chosen: None,
                reason: rule.as_str().to_owned(),
                others: Vec::new(),
                filtered: board
                    .graph
                    .task(*card)
                    .map(|task| {
                        doers::choose_with(&needs_of(task), cast, &record, strategy, weights)
                            .map(|suggestion| suggestion.filtered)
                            .unwrap_or_default()
                    })
                    .unwrap_or_default(),
            }),
            _ => None,
        };
        if let Some(chosen) = decision
            .as_ref()
            .and_then(|decision| decision.chosen.as_ref())
        {
            record.add(&chosen.who, true, false);
        }
        board
            .assignments
            .apply(&change, at)
            .map_err(|why| not_dispatched(&why.to_string()))?;
        thread_flow_domain::entry::apply(&mut board.graph, &change)
            .map_err(|why| not_dispatched(&format!("{why:?}")))?;
        store
            .append(&thread_flow_domain::entry::Entry {
                writer: Writer::Person,
                at,
                change,
            })
            .map_err(|err| broken(&err.to_string()))?;
        if let Some(decision) = decision {
            decisions.push(decision);
        }
    }
    Ok(decisions)
}

/// The assignments in the ledger that are blocked, with their reason. This is
/// what `wait-notify` reads for `ATTN-blocked`.
#[must_use]
pub fn blocked(board: &Board) -> Vec<&Assignment> {
    board
        .assignments
        .assignments()
        .filter(|assignment| assignment.state() == AssignmentState::Blocked)
        .collect()
}

/// The assignment rule for a card, as a readable reason.
#[must_use]
pub fn reason_of(board: &Board, card: TaskId) -> Option<&Reason> {
    board
        .assignments
        .assignment(card)
        .map(thread_flow_domain::assignment::Assignment::rule)
}

fn who_does(doer: &Doer) -> Who {
    match doer {
        Doer::Person => Who::Person,
        Doer::Character { model } => Who::Character {
            name: model.clone(),
        },
        Doer::Nobody => Who::Nobody,
    }
}

fn cost_text(cost: f64) -> String {
    if cost.is_finite() {
        format!("{cost:.2}")
    } else {
        String::new()
    }
}

/// The roster: the cast, each with what it can do and what it runs now; every
/// assignment that is not blocked; every blocked card once with its unmet
/// need; and the last choice with its reason (`DSP-roster`).
#[must_use]
pub fn roster(
    board: &Board,
    cast: &[DoerInfo],
    running: &[TaskId],
    attention: AttentionView,
) -> RosterView {
    let doers = cast
        .iter()
        .map(|doer| RosterDoer {
            who: who_does(&doer.who.task_doer()),
            capabilities: doer.capabilities.clone(),
            free_now: doer.free_now,
            cost: cost_text(doer.cost),
            running: running
                .iter()
                .filter(|id| {
                    board
                        .graph
                        .task(**id)
                        .is_some_and(|task| task.doer() == &doer.who.task_doer())
                })
                .map(|id| id.number())
                .collect(),
        })
        .collect();
    let mut cards = Vec::new();
    let mut blocked = Vec::new();
    let mut last: Option<&Assignment> = None;
    for assignment in board.assignments.assignments() {
        let Some(task) = board.graph.task(assignment.card()) else {
            continue;
        };
        if assignment.state() == AssignmentState::Blocked {
            blocked.push(BlockedCard {
                number: assignment.card().number(),
                what: task.what().as_str().to_owned(),
                reason: assignment.rule().as_str().to_owned(),
                filtered: doers::choose(
                    task.needs(),
                    cast,
                    &Record::from_graph(&board.graph),
                    Strategy::CapabilityFirst,
                )
                .filtered
                .into_iter()
                .map(|missed| FilteredDoer {
                    doer: who_does(&missed.doer.who.task_doer()),
                    missed: missed.missed,
                })
                .collect(),
            });
            continue;
        }
        cards.push(RosterCard {
            number: assignment.card().number(),
            what: task.what().as_str().to_owned(),
            doer: who_does(task.doer()),
            state: assignment.state().as_str().to_owned(),
            reason: assignment.rule().as_str().to_owned(),
        });
        if task.doer() != &Doer::Nobody
            && last.is_none_or(|before| assignment.since() >= before.since())
        {
            last = Some(assignment);
        }
    }
    let last = last.map(|assignment| RosterChoice {
        card: assignment.card().number(),
        doer: board
            .graph
            .task(assignment.card())
            .map_or(Who::Nobody, |task| who_does(task.doer())),
        reason: assignment.rule().as_str().to_owned(),
    });
    RosterView {
        doers,
        cards,
        blocked,
        last,
        attention,
    }
}
