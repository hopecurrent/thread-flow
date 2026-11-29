// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What a timer does to a commitment: it ends one that has not ended as
//! lapsed, and leaves an ended one as it was.

mod common;

use common::{accepted, terms};
use thread_flow_domain::commitment::{Commitment, Move, NotAllowed, Party, State};

const NOT_ENDED: [State; 4] = [
    State::Requested,
    State::Countered,
    State::Promised,
    State::ReportedDone,
];
const ENDED: [State; 5] = [
    State::Accepted,
    State::Declined,
    State::Withdrawn,
    State::Released,
    State::Lapsed,
];

/// A timer sets an open commitment to `lapsed` (`TASK-lapse`).
#[test]
fn a_timer_lapses_every_state_that_has_not_ended() {
    NOT_ENDED.into_iter().for_each(|state| {
        assert_eq!(state.lapsed(), Some(State::Lapsed), "{state:?}");
    });
}

/// A lapse on an ended task applies and changes nothing (`TASK-lapse`).
#[test]
fn a_timer_leaves_every_ended_state() {
    ENDED.into_iter().for_each(|state| {
        assert_eq!(state.lapsed(), None, "{state:?}");
    });
}

#[test]
fn lapsed_is_ended() {
    assert!(State::Lapsed.is_ended());
}

#[test]
fn no_move_leaves_lapsed() {
    let moves = [
        Move::Promise,
        Move::Decline,
        Move::Counter,
        Move::Withdraw,
        Move::Release,
        Move::ReportDone,
        Move::Accept,
        Move::Reject,
    ];
    [Party::Requester, Party::Performer]
        .into_iter()
        .for_each(|by| {
            moves.iter().for_each(|&mv| {
                assert_eq!(
                    State::Lapsed.after(by, mv),
                    Err(NotAllowed {
                        from: State::Lapsed,
                        by,
                        mv
                    })
                );
            });
        });
}

#[test]
fn a_refusal_names_lapsed() {
    let refused = State::Lapsed.after(Party::Requester, Move::Withdraw);
    assert_eq!(
        refused.map_err(|e| e.to_string()),
        Err("the requester may not withdraw a lapsed commitment".to_owned())
    );
}

#[test]
fn a_timer_lapses_a_requested_commitment() {
    let mut c = Commitment::request(terms("paint the fence"));
    c.lapse();
    assert_eq!(c.state(), State::Lapsed);
}

#[test]
fn a_timer_leaves_an_accepted_commitment() {
    let mut c = accepted("paint the fence");
    c.lapse();
    assert_eq!(c.state(), State::Accepted);
}

#[test]
fn a_lapse_drops_the_offer() {
    let mut c = Commitment::request(terms("paint the fence"));
    c.counter(terms("paint half the fence")).expect("a counter");
    c.lapse();
    assert_eq!(c.offer(), None);
}
