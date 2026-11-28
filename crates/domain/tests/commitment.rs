// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A commitment's states and moves (`src/commitment.rs`), against the table in
//!

use thread_flow_domain::commitment::{Move, NotAllowed, Party, State};

const STATES: [State; 8] = [
    State::Requested,
    State::Countered,
    State::Promised,
    State::ReportedDone,
    State::Accepted,
    State::Declined,
    State::Withdrawn,
    State::Released,
];
const PARTIES: [Party; 2] = [Party::Requester, Party::Performer];
const MOVES: [Move; 8] = [
    Move::Promise,
    Move::Decline,
    Move::Counter,
    Move::Withdraw,
    Move::Release,
    Move::ReportDone,
    Move::Accept,
    Move::Reject,
];

/// Every move the table allows, with the state it leads to; the known answer.
const ALLOWED: [(State, Party, Move, State); 11] = [
    (
        State::Requested,
        Party::Performer,
        Move::Promise,
        State::Promised,
    ),
    (
        State::Requested,
        Party::Performer,
        Move::Decline,
        State::Declined,
    ),
    (
        State::Requested,
        Party::Performer,
        Move::Counter,
        State::Countered,
    ),
    (
        State::Requested,
        Party::Requester,
        Move::Withdraw,
        State::Withdrawn,
    ),
    (
        State::Countered,
        Party::Requester,
        Move::Accept,
        State::Promised,
    ),
    (
        State::Countered,
        Party::Requester,
        Move::Withdraw,
        State::Withdrawn,
    ),
    (
        State::Promised,
        Party::Performer,
        Move::ReportDone,
        State::ReportedDone,
    ),
    (
        State::Promised,
        Party::Performer,
        Move::Release,
        State::Released,
    ),
    (
        State::Promised,
        Party::Requester,
        Move::Withdraw,
        State::Withdrawn,
    ),
    (
        State::ReportedDone,
        Party::Requester,
        Move::Accept,
        State::Accepted,
    ),
    (
        State::ReportedDone,
        Party::Requester,
        Move::Reject,
        State::Promised,
    ),
];

/// Walks a new commitment through the moves, in order.
fn walk(moves: &[(Party, Move)]) -> Result<State, NotAllowed> {
    moves
        .iter()
        .try_fold(State::Requested, |state, &(by, mv)| state.after(by, mv))
}

#[test]
fn a_new_commitment_is_requested() {
    assert_eq!(walk(&[]), Ok(State::Requested));
}

#[test]
fn the_main_line_ends_accepted() {
    let line = [
        (Party::Performer, Move::Promise),
        (Party::Performer, Move::ReportDone),
        (Party::Requester, Move::Accept),
    ];
    assert_eq!(walk(&line), Ok(State::Accepted));
}

#[test]
fn a_rejected_report_goes_back_to_promised() {
    let line = [
        (Party::Performer, Move::Promise),
        (Party::Performer, Move::ReportDone),
        (Party::Requester, Move::Reject),
    ];
    assert_eq!(walk(&line), Ok(State::Promised));
}

#[test]
fn every_allowed_move_leads_where_the_table_says() {
    ALLOWED.into_iter().for_each(|(from, by, mv, to)| {
        assert_eq!(from.after(by, mv), Ok(to), "{from:?}, {by:?} {mv:?}");
    });
}

#[test]
fn every_other_move_is_refused() {
    STATES.into_iter().for_each(|from| {
        PARTIES.into_iter().for_each(|by| {
            MOVES.into_iter().for_each(|mv| {
                if !ALLOWED
                    .iter()
                    .any(|&(f, b, m, _)| (f, b, m) == (from, by, mv))
                {
                    assert_eq!(
                        from.after(by, mv),
                        Err(NotAllowed { from, by, mv }),
                        "{from:?}, {by:?} {mv:?}"
                    );
                }
            });
        });
    });
}

#[test]
fn only_the_four_ends_are_ended() {
    let ended: Vec<State> = STATES.into_iter().filter(|s| s.is_ended()).collect();
    assert_eq!(
        ended,
        [
            State::Accepted,
            State::Declined,
            State::Withdrawn,
            State::Released
        ]
    );
}

#[test]
fn a_refusal_says_the_state_the_party_and_the_move() {
    let refused = State::Requested.after(Party::Requester, Move::Promise);
    let text = refused.map_err(|e| e.to_string());
    assert_eq!(
        text,
        Err("the requester may not promise a requested commitment".to_owned())
    );
}
