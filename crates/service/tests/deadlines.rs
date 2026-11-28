// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A run's time bound as an event (`src/core.rs`, `Event::Due`): a run that
//! starts asks the program for an alarm at its bound, the alarm's firing
//! comes back as an event like any other, and a run past its bound is
//! stopped then, even when its host never asks for another context.

mod common;

use common::{Kit, kit_up};
use std::time::Duration;
use thread_flow_ports::host::{Ending, FromHost, ToHost};
use thread_flow_protocol::{Action, DoerChoice, Intent, Part, StateName, View};
use thread_flow_service::core::{Alarm, Event};
use thread_flow_service::runs::{RUN_TIME_MOST, run_id};

const LASTED: &str = "the run lasted longer than a run may and was stopped";

/// A core whose host is up, with one character's card at work, and the alarms
/// its start asked for already taken.
fn working() -> (Kit, u64) {
    let mut kit = kit_up();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    assert_eq!(kit.started(), vec![run_id(card)]);
    (kit, card)
}

/// The runs the host was told to stop, in order.
fn stops(kit: &Kit) -> Vec<String> {
    kit.host
        .records()
        .into_iter()
        .filter_map(|record| match record {
            ToHost::Stop { run } => Some(run),
            _ => None,
        })
        .collect()
}

fn due(kit: &mut Kit, card: u64) -> Vec<View> {
    kit.core.handle(Event::Due { card })
}

/// The core asked for one alarm since the last look, for `card`, `after`
/// from now.
fn assert_armed_once(kit: &mut Kit, card: u64, after: Duration) {
    assert_eq!(kit.core.take_alarms(), vec![Alarm::Arm { card, after }]);
}

#[test]
fn a_run_that_starts_asks_for_an_alarm_at_its_time_bound() {
    let (mut kit, card) = working();
    assert_armed_once(&mut kit, card, RUN_TIME_MOST);
}

#[test]
fn the_alarms_once_taken_are_not_given_again() {
    let (mut kit, _) = working();
    kit.core.take_alarms();
    assert_eq!(kit.core.take_alarms(), Vec::new());
}

#[test]
fn a_due_at_the_bound_stops_the_run_with_no_request_from_the_host() {
    let (mut kit, card) = working();
    kit.clock.tick(RUN_TIME_MOST);
    due(&mut kit, card);
    assert_eq!(stops(&kit), vec![run_id(card)]);
}

#[test]
fn a_due_at_the_bound_keeps_a_fault_on_the_card() {
    let (mut kit, card) = working();
    kit.clock.tick(RUN_TIME_MOST);
    let views = due(&mut kit, card);
    assert!(views.contains(&View::Changed));
    assert!(
        kit.faults()
            .contains(&(Part::Run, Some(card), String::from(LASTED)))
    );
}

#[test]
fn a_run_stopped_by_its_alarm_gives_the_task_back_when_the_host_settles_it() {
    let (mut kit, card) = working();
    kit.clock.tick(RUN_TIME_MOST);
    due(&mut kit, card);
    kit.settle(card, Ending::Stopped, 0);
    assert_eq!(kit.card(card).state, StateName::Released);
}

#[test]
fn a_due_before_the_bound_stops_nothing() {
    let (mut kit, card) = working();
    kit.clock.tick(Duration::from_secs(60));
    due(&mut kit, card);
    assert!(stops(&kit).is_empty());
    assert!(kit.faults().is_empty());
}

#[test]
fn a_due_before_the_bound_asks_again_for_the_time_left() {
    let (mut kit, card) = working();
    kit.core.take_alarms();
    kit.clock.tick(Duration::from_secs(60));
    due(&mut kit, card);
    assert_armed_once(&mut kit, card, RUN_TIME_MOST - Duration::from_secs(60));
}

#[test]
fn a_due_for_a_card_with_no_run_changes_nothing() {
    let (mut kit, _) = working();
    kit.core.take_alarms();
    kit.clock.tick(RUN_TIME_MOST * 2);
    assert_eq!(due(&mut kit, 9), Vec::new());
    assert!(stops(&kit).is_empty());
    assert_eq!(kit.core.take_alarms(), Vec::new());
}

#[test]
fn a_run_that_settles_asks_for_its_alarm_to_be_taken_back() {
    let (mut kit, card) = working();
    kit.core.take_alarms();
    kit.settle_done(card, "done");
    assert!(kit.core.take_alarms().contains(&Alarm::Disarm { card }));
}

#[test]
fn a_lost_host_takes_back_the_alarm_of_every_run() {
    let mut kit = kit_up();
    let one = kit.new_card("one", DoerChoice::Character, &[]);
    let two = kit.new_card("two", DoerChoice::Character, &[]);
    kit.core.take_alarms();
    kit.ready();
    let alarms = kit.core.take_alarms();
    assert!(alarms.contains(&Alarm::Disarm { card: one }));
    assert!(alarms.contains(&Alarm::Disarm { card: two }));
}

#[test]
fn a_host_that_says_it_is_ready_again_takes_back_the_alarm_of_every_run() {
    let (mut kit, card) = working();
    kit.core.take_alarms();
    kit.host_says(FromHost::Ready {
        versions: String::new(),
    });
    assert!(kit.core.take_alarms().contains(&Alarm::Disarm { card }));
}

#[test]
fn a_due_left_from_an_earlier_run_does_not_stop_a_later_run_on_the_same_card() {
    let (mut kit, card) = working();
    kit.clock.tick(RUN_TIME_MOST / 2);
    kit.settle_done(card, "a first try");
    kit.intent(Intent::Move {
        card,
        action: Action::Reject,
    });
    assert_eq!(kit.started().len(), 2, "the card started again");
    kit.clock.tick(RUN_TIME_MOST / 2);
    due(&mut kit, card);
    assert!(stops(&kit).is_empty());
}

#[test]
fn a_due_from_an_earlier_run_arms_the_later_run_for_its_own_time_left() {
    let (mut kit, card) = working();
    kit.clock.tick(RUN_TIME_MOST / 2);
    kit.settle_done(card, "a first try");
    kit.intent(Intent::Move {
        card,
        action: Action::Reject,
    });
    kit.core.take_alarms();
    kit.clock.tick(Duration::from_secs(60));
    due(&mut kit, card);
    assert_armed_once(&mut kit, card, RUN_TIME_MOST - Duration::from_secs(60));
}
