// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A commitment's terms and counters.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod common;

use common::{accepted, terms};
use thread_flow_domain::commitment::{
    BadWhat, Commitment, Move, NotAllowed, Party, State, Terms, What,
};

fn countered() -> Commitment {
    let mut c = Commitment::request(terms("paint the fence"));
    c.counter(terms("paint half the fence")).expect("a counter");
    c
}

#[test]
fn a_what_of_the_largest_size_is_taken() {
    let text = "a".repeat(1000);
    assert_eq!(What::new(&text).map(|w| w.as_str().len()), Ok(1000));
}

#[test]
fn a_what_counts_bytes_not_letters() {
    let text = "é".repeat(500);
    assert!(What::new(&text).is_ok());
    assert_eq!(
        What::new(&format!("{text}a")).map(|_| ()),
        Err(BadWhat::TooLong { bytes: 1001 })
    );
}

#[test]
fn a_what_over_the_largest_size_is_refused() {
    let text = "a".repeat(1001);
    assert_eq!(
        What::new(&text).map(|_| ()),
        Err(BadWhat::TooLong { bytes: 1001 })
    );
}

#[test]
fn an_empty_what_is_refused() {
    assert_eq!(What::new("").map(|_| ()), Err(BadWhat::Empty));
}

#[test]
fn a_refused_what_says_why() {
    assert_eq!(
        BadWhat::TooLong { bytes: 1001 }.to_string(),
        "what is 1001 bytes, over the largest, 1000"
    );
    assert_eq!(BadWhat::Empty.to_string(), "what is empty");
}

#[test]
fn a_request_holds_its_terms_and_no_offer() {
    let by = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let asked = Terms {
        what: What::new("paint the fence").expect("a short what"),
        by: Some(by),
    };
    let c = Commitment::request(asked.clone());
    assert_eq!(
        (c.state(), c.terms(), c.offer()),
        (State::Requested, &asked, None)
    );
}

#[test]
fn a_counter_holds_the_offer_beside_the_terms() {
    let c = countered();
    assert_eq!(
        (c.state(), c.terms(), c.offer()),
        (
            State::Countered,
            &terms("paint the fence"),
            Some(&terms("paint half the fence"))
        )
    );
}

#[test]
fn accepting_a_counter_makes_the_offer_the_terms() {
    let mut c = countered();
    c.make(Party::Requester, Move::Accept).expect("an accept");
    assert_eq!(
        (c.state(), c.terms(), c.offer()),
        (State::Promised, &terms("paint half the fence"), None)
    );
}

#[test]
fn withdrawing_after_a_counter_drops_the_offer() {
    let mut c = countered();
    c.make(Party::Requester, Move::Withdraw)
        .expect("a withdrawal");
    assert_eq!(
        (c.state(), c.terms(), c.offer()),
        (State::Withdrawn, &terms("paint the fence"), None)
    );
}

#[test]
fn a_counter_after_a_promise_is_refused_and_changes_nothing() {
    let mut c = Commitment::request(terms("paint the fence"));
    c.make(Party::Performer, Move::Promise).expect("a promise");
    assert_eq!(
        c.counter(terms("paint half the fence")),
        Err(NotAllowed {
            from: State::Promised,
            by: Party::Performer,
            mv: Move::Counter
        })
    );
    assert_eq!((c.state(), c.offer()), (State::Promised, None));
}

#[test]
fn a_refused_move_changes_nothing() {
    let mut c = Commitment::request(terms("paint the fence"));
    assert_eq!(
        c.make(Party::Requester, Move::Accept),
        Err(NotAllowed {
            from: State::Requested,
            by: Party::Requester,
            mv: Move::Accept
        })
    );
    assert_eq!(c.state(), State::Requested);
}

#[test]
fn the_main_line_keeps_the_terms() {
    let c = accepted("paint the fence");
    assert_eq!(
        (c.state(), c.terms()),
        (State::Accepted, &terms("paint the fence"))
    );
}

#[test]
#[should_panic(expected = "a counter carries terms")]
fn a_counter_without_terms_is_a_bug() {
    let mut c = Commitment::request(terms("paint the fence"));
    let _ = c.make(Party::Performer, Move::Counter);
}

#[test]
fn by_when_is_a_point_in_time() {
    let by = SystemTime::now();
    let c = Commitment::request(Terms {
        what: What::new("paint the fence").expect("a short what"),
        by: Some(by),
    });
    assert_eq!(c.terms().by, Some(by));
}
