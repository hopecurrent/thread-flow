// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The alarms the core asks for, armed on tokio's timers (`src/actor.rs`).

mod common;

use common::WAIT;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;
use thread_flow_server::actor::Timers;
use thread_flow_service::core::Alarm;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("a runtime")
}

fn timers(runtime: &tokio::runtime::Runtime) -> (Timers, mpsc::Receiver<u64>) {
    let (fired, heard) = mpsc::channel();
    let timers = Timers::new(
        runtime.handle().clone(),
        Arc::new(move |card| {
            // The test may have stopped listening.
            fired.send(card).ok();
        }),
    );
    (timers, heard)
}

const SOON: Duration = Duration::from_millis(20);

/// Long enough that an alarm armed for [`SOON`] would have gone off.
const QUIET: Duration = Duration::from_millis(300);

#[test]
fn an_armed_alarm_goes_off_for_its_card() {
    let runtime = runtime();
    let (mut timers, heard) = timers(&runtime);
    timers.apply(Alarm::Arm {
        card: 4,
        after: SOON,
    });
    assert_eq!(heard.recv_timeout(WAIT), Ok(4));
}

#[test]
fn an_alarm_goes_off_once() {
    let runtime = runtime();
    let (mut timers, heard) = timers(&runtime);
    timers.apply(Alarm::Arm {
        card: 4,
        after: SOON,
    });
    assert_eq!(heard.recv_timeout(WAIT), Ok(4));
    assert!(heard.recv_timeout(QUIET).is_err());
}

#[test]
fn an_alarm_taken_back_does_not_go_off() {
    let runtime = runtime();
    let (mut timers, heard) = timers(&runtime);
    timers.apply(Alarm::Arm {
        card: 4,
        after: SOON,
    });
    timers.apply(Alarm::Disarm { card: 4 });
    assert!(heard.recv_timeout(QUIET).is_err());
    assert_eq!(timers.armed(), 0);
}

#[test]
fn an_alarm_armed_again_replaces_the_one_before() {
    let runtime = runtime();
    let (mut timers, heard) = timers(&runtime);
    timers.apply(Alarm::Arm {
        card: 4,
        after: SOON,
    });
    timers.apply(Alarm::Arm {
        card: 4,
        after: SOON * 2,
    });
    assert_eq!(heard.recv_timeout(WAIT), Ok(4));
    assert!(heard.recv_timeout(QUIET).is_err());
    assert_eq!(timers.armed(), 1);
}

#[test]
fn alarms_for_two_cards_both_go_off() {
    let runtime = runtime();
    let (mut timers, heard) = timers(&runtime);
    timers.apply(Alarm::Arm {
        card: 1,
        after: SOON,
    });
    timers.apply(Alarm::Arm {
        card: 2,
        after: SOON,
    });
    let mut cards = vec![
        heard.recv_timeout(WAIT).expect("one"),
        heard.recv_timeout(WAIT).expect("two"),
    ];
    cards.sort_unstable();
    assert_eq!(cards, vec![1, 2]);
}

#[test]
fn taking_back_an_alarm_never_armed_changes_nothing() {
    let runtime = runtime();
    let (mut timers, heard) = timers(&runtime);
    timers.apply(Alarm::Disarm { card: 9 });
    assert_eq!(timers.armed(), 0);
    assert!(heard.recv_timeout(QUIET).is_err());
}
