// SPDX-License-Identifier: LicenseRef-Proprietary
//! The assignment ledger's writes: the one place the service adds an
//! assignment entry, and the checks it makes first (`ASG-*` in
//! `specs/03-service.md`).

use std::time::{Duration, SystemTime};

use thread_flow_domain::assignment::{
    Assignment, AssignmentLedger, AssignmentState, ClaimTo, Refused, Role, Rule, WaitOn, WakeTo,
};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::Doer;
use thread_flow_ports::Store;
use thread_flow_protocol::{ErrorKind, Failed, failed};

use crate::cards::Board;

/// The rule an assignment names when the card's own doer takes it.
pub const RULE_CARD_DOER: &str = "the card's own doer";

fn broken(text: &str) -> Failed {
    failed(ErrorKind::BrokenStore, text)
}

fn refused(why: &Refused) -> Failed {
    failed(ErrorKind::Refused, &why.to_string())
}

/// The wait a send enters: the message's recipients are the people expected
/// to answer, and the dispatcher looks again a minute later (`MAIL-wait`).
pub const REPLY_CHECK: Duration = Duration::from_secs(60);

/// How often the dispatcher looks again at work it waits on, such as the
/// gate a code run leaves for (`RUN-forge-flow`).
pub const CHECK_AGAIN: Duration = Duration::from_secs(60);

/// Writes one assignment change after the ledger accepts it. The ledger is
/// left as the store now stands.
///
/// # Errors
///
/// [`ErrorKind::Refused`] when the change does not apply, and nothing is
/// written; [`ErrorKind::BrokenStore`] when the store refuses the entry.
pub fn write(
    store: &mut dyn Store,
    ledger: &mut AssignmentLedger,
    writer: Writer,
    at: SystemTime,
    change: Change,
) -> Result<(), Failed> {
    let mut next = ledger.clone();
    next.apply(&change, at).map_err(|why| refused(&why))?;
    store
        .append(&Entry { writer, at, change })
        .map_err(|err| broken(&err.to_string()))?;
    *ledger = next;
    Ok(())
}

/// The writer that acts for the card: its character, or the person when no
/// character does it.
#[must_use]
pub fn writer_for(board: &Board, card: TaskId) -> Writer {
    match board.graph.task(card).map(|task| task.doer().clone()) {
        Some(Doer::Character { model }) => Writer::Character(model),
        _ => Writer::Person,
    }
}

/// Makes the card's assignment running before a send records its wait. A card
/// with no live assignment gets one for its own doer; a claimed assignment is
/// started; a running one is left as it is.
///
/// # Errors
///
/// [`ErrorKind::Refused`] when the card waits, or when an entry does not
/// apply; [`ErrorKind::BrokenStore`] when the store refuses an entry.
pub fn ensure_running(
    store: &mut dyn Store,
    board: &mut Board,
    writer: Writer,
    at: SystemTime,
    card: TaskId,
) -> Result<(), Failed> {
    let state = board.assignments.assignment(card).map(Assignment::state);
    match state {
        Some(AssignmentState::Running) => Ok(()),
        Some(AssignmentState::Claimed | AssignmentState::Offered) => {
            start_claim(store, board, writer, at, card)
        }
        Some(AssignmentState::Waiting) => Err(refused(&Refused::Waiting(card))),
        Some(
            AssignmentState::Finished
            | AssignmentState::Failed
            | AssignmentState::Released
            | AssignmentState::Blocked,
        )
        | None => {
            let doer = board
                .graph
                .task(card)
                .map_or(Doer::Nobody, |task| task.doer().clone());
            let rule = Rule::new(RULE_CARD_DOER.to_owned())
                .map_err(|bad| failed(ErrorKind::BadText, &bad.to_string()))?;
            write(
                store,
                &mut board.assignments,
                writer.clone(),
                at,
                Change::Assign {
                    card,
                    doer,
                    role: Role::Doer,
                    rule,
                },
            )?;
            start_claim(store, board, writer, at, card)
        }
    }
}

/// Takes an offered assignment and starts it, or starts a claimed one. An
/// offered assignment takes two entries; a claimed one takes one.
fn start_claim(
    store: &mut dyn Store,
    board: &mut Board,
    writer: Writer,
    at: SystemTime,
    card: TaskId,
) -> Result<(), Failed> {
    let offered = board
        .assignments
        .assignment(card)
        .is_some_and(|assignment| assignment.state() == AssignmentState::Offered);
    if offered {
        let claim = board
            .assignments
            .claim(card, ClaimTo::Claimed)
            .map_err(|why| refused(&why))?;
        write(
            store,
            &mut board.assignments,
            writer.clone(),
            at,
            Change::claim(claim),
        )?;
    }
    let claim = board
        .assignments
        .claim(card, ClaimTo::Running)
        .map_err(|why| refused(&why))?;
    write(
        store,
        &mut board.assignments,
        writer,
        at,
        Change::claim(claim),
    )
}

/// Records the card's one wait. The card must be running (`ASG-wait`).
///
/// # Errors
///
/// [`ErrorKind::Refused`] when the wait does not apply, and nothing is
/// written; [`ErrorKind::BrokenStore`] when the store refuses the entry.
#[allow(
    clippy::too_many_arguments,
    reason = "the wait names its bound on both sides, as the entry does"
)]
pub fn wait(
    store: &mut dyn Store,
    board: &mut Board,
    writer: Writer,
    at: SystemTime,
    card: TaskId,
    on: WaitOn,
    deadline: Option<SystemTime>,
    next_check: Option<Duration>,
) -> Result<(), Failed> {
    write(
        store,
        &mut board.assignments,
        writer,
        at,
        Change::Wait {
            card,
            on,
            deadline,
            next_check,
        },
    )
}

/// Wakes a waiting card, the only way out of waiting (`ASG-wake`).
///
/// # Errors
///
/// [`ErrorKind::Refused`] when the card is not waiting; [`ErrorKind::BrokenStore`]
/// when the store refuses the entry.
pub fn wake(
    store: &mut dyn Store,
    board: &mut Board,
    writer: Writer,
    at: SystemTime,
    card: TaskId,
    to: WakeTo,
) -> Result<(), Failed> {
    write(
        store,
        &mut board.assignments,
        writer,
        at,
        Change::Wake { card, to },
    )
}

/// Ends a live assignment with or without its work. A waiting assignment is
/// left for [`wake`] (`ASG-wake`).
///
/// # Errors
///
/// [`ErrorKind::Refused`] when the assignment is not live or is waiting;
/// [`ErrorKind::BrokenStore`] when the store refuses the entry.
pub fn end(
    store: &mut dyn Store,
    board: &mut Board,
    writer: Writer,
    at: SystemTime,
    card: TaskId,
    finished: bool,
) -> Result<(), Failed> {
    let live = board
        .assignments
        .assignment(card)
        .is_some_and(|assignment| {
            matches!(
                assignment.state(),
                AssignmentState::Claimed | AssignmentState::Running
            )
        });
    if !live {
        return Ok(());
    }
    let change = if finished {
        Change::Finish { card }
    } else {
        Change::Fail { card }
    };
    write(store, &mut board.assignments, writer, at, change)
}
