// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The strand each event belongs to (`src/core.rs`, `Event::card`): the card
//! whose order a strand keeps, or none for an event that belongs to no single
//! card.

use thread_flow_ports::host::{Ending, FromHost};
use thread_flow_protocol::{Action, Intent, ViewRef};
use thread_flow_service::core::Event;

#[test]
fn a_card_event_names_its_card() {
    assert_eq!(Event::Due { card: 7 }.card(), Some(7));
    assert_eq!(
        Event::Intent(Intent::Stop { card: 9 }).card(),
        Some(9),
        "an intent on a card belongs to that card's strand"
    );
    assert_eq!(
        Event::Intent(Intent::Show {
            view: ViewRef::Card { number: 4 },
        })
        .card(),
        Some(4)
    );
}

#[test]
fn a_host_record_names_its_run_s_card() {
    let settled = |run: &str| {
        Event::Host(FromHost::Settled {
            run: String::from(run),
            ending: Ending::Stopped,
            spent_ms: 0,
        })
        .card()
    };
    assert_eq!(settled("card-11"), Some(11));
    assert_eq!(settled("draft-4"), Some(4));
    assert_eq!(settled("explain-2"), Some(2));
    assert_eq!(
        Event::Host(FromHost::Fault {
            run: Some(String::from("explain-2")),
            text: String::from("it broke"),
        })
        .card(),
        Some(2)
    );
}

#[test]
fn an_event_that_belongs_to_no_card_names_none() {
    assert_eq!(
        Event::Intent(Intent::Show {
            view: ViewRef::List
        })
        .card(),
        None
    );
    assert_eq!(
        Event::Intent(Intent::Move {
            card: 5,
            action: Action::Withdraw,
        })
        .card(),
        Some(5)
    );
    assert_eq!(
        Event::Host(FromHost::Ready {
            versions: String::from("test"),
        })
        .card(),
        None
    );
    assert_eq!(
        Event::Host(FromHost::Fault {
            run: None,
            text: String::from("it broke"),
        })
        .card(),
        None
    );
}
