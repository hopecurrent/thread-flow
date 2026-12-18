// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Runs and their grants (`src/runs.rs`): run ids, the steps a tool takes,
//! what a run may still do on the device, and the set of live runs with its
//! cap.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

mod common;

use common::Seeded;
use proptest::prelude::*;
use rstest::rstest;
use thread_flow_protocol::{ActionKind, Proposal, RunState};
use thread_flow_service::runs::{
    CHARACTERS_MOST, HostState, Lasting, PROPOSALS_MOST, Pending, Run, Runs, Step, card_of, run_id,
    steps_of,
};

const STEPS: [Step; 3] = [Step::Read, Step::Write, Step::Email];

fn pending(id: u64) -> Pending {
    Pending {
        id,
        tool: String::from("email"),
        action: ActionKind::Send,
        summary: String::from("email bob: hi"),
        bound: String::from("bob\nhi"),
    }
}

#[test]
fn the_bounds_on_runs_are_the_documented_ones() {
    // A card breaks into parts that run at once, so more than a
    // couple may be live; the bound still holds the host and the spend.
    assert_eq!(CHARACTERS_MOST, 8);
    assert_eq!(PROPOSALS_MOST, 16);
}

#[test]
fn run_id_names_the_card() {
    assert_eq!(run_id(0), "card-0");
    assert_eq!(run_id(17), "card-17");
    assert_eq!(run_id(u64::MAX), "card-18446744073709551615");
}

#[rstest]
fn card_of_gives_back_the_card_of_every_run_id(
    #[values(0, 1, 9, 10, 255, 1 << 40, u64::MAX - 1, u64::MAX)] card: u64,
) {
    assert_eq!(card_of(&run_id(card)), Some(card));
}

#[rstest]
#[case("")]
#[case("card")]
#[case("card-")]
#[case("card-+1")]
#[case("card--1")]
#[case("card-1x")]
#[case("card-x1")]
#[case("card- 1")]
#[case("card-1 ")]
#[case("card-1\n")]
#[case("card-1.0")]
#[case("card-0x10")]
#[case("card-١")]
#[case("run-1")]
#[case("Card-1")]
#[case("CARD-1")]
#[case(" card-1")]
#[case("card_1")]
#[case("1")]
#[case("card-card-1")]
fn card_of_refuses_ids_that_are_not_a_cards(#[case] odd: &str) {
    assert_eq!(card_of(odd), None, "{odd:?}");
}

#[test]
fn card_of_refuses_a_number_larger_than_a_card_can_have() {
    assert_eq!(card_of("card-18446744073709551616"), None);
    assert_eq!(card_of("card-99999999999999999999999999999999999999"), None);
}

/// "card-01" is not an id `run_id` ever gives, so it is not one of the core's.
#[test]
fn card_of_refuses_a_number_with_leading_zeros() {
    assert_eq!(card_of("card-01"), None);
    assert_eq!(card_of("card-000"), None);
}

#[test]
fn steps_of_read_is_one_read() {
    assert_eq!(steps_of("read"), &[Step::Read]);
}

/// `WEAVE-list-tool`.
#[test]
fn steps_of_weaves_is_one_read() {
    assert_eq!(steps_of("weaves"), &[Step::Read]);
}

/// `RUN-look-up`.
#[test]
fn steps_of_look_up_is_one_read() {
    assert_eq!(steps_of("look-up"), &[Step::Read]);
}

#[test]
fn steps_of_edit_and_write_are_a_read_and_a_write() {
    assert_eq!(steps_of("edit"), &[Step::Read, Step::Write]);
    assert_eq!(steps_of("write"), &[Step::Read, Step::Write]);
}

#[test]
fn steps_of_email_is_one_email() {
    assert_eq!(steps_of("email"), &[Step::Email]);
}

#[rstest]
#[case("")]
#[case("bash")]
#[case("Read")]
#[case("write ")]
#[case("email,read")]
fn steps_of_a_tool_the_core_does_not_know_are_none(#[case] tool: &str) {
    assert!(steps_of(tool).is_empty(), "{tool:?}");
}

#[test]
fn pending_proposal_is_what_a_cards_view_shows() {
    assert_eq!(
        pending(41).proposal(),
        Proposal {
            ask: String::from("41"),
            action: ActionKind::Send,
            tool: String::from("email"),
            summary: String::from("email bob: hi"),
        }
    );
}

#[test]
fn a_new_run_is_on_its_card_with_nothing_waiting() {
    let run = Run::new(5);
    assert_eq!(run.card, 5);
    assert!(run.pending.is_empty());
}

#[rstest]
fn a_new_run_has_no_grant_for_any_step(#[values(Step::Read, Step::Write, Step::Email)] step: Step) {
    let mut run = Run::new(5);
    assert!(!run.take(step), "{step:?}");
}

#[test]
fn run_state_is_working_until_something_waits_for_the_person() {
    let mut run = Run::new(5);
    assert_eq!(run.state(), RunState::Working);
    run.pending.push(pending(1));
    assert_eq!(run.state(), RunState::Asks);
    run.pending.clear();
    assert_eq!(run.state(), RunState::Working);
}

proptest! {
    #[test]
    fn granting_read_for_the_run_lets_it_read_again_and_again_and_nothing_else(
        count in 1usize..100,
    ) {
        let mut run = Run::new(5);
        run.grant("read", Lasting::TheRun);
        prop_assert!((0..count).all(|_| run.take(Step::Read)));
        prop_assert!(!run.take(Step::Write));
        prop_assert!(!run.take(Step::Email));
    }
}

#[test]
fn granting_read_for_one_step_still_grants_reading_for_the_run() {
    let mut run = Run::new(5);
    run.grant("read", Lasting::OneStep);
    assert!(run.take(Step::Read));
    assert!(run.take(Step::Read));
    assert!(!run.take(Step::Write));
}

proptest! {
    #[test]
    fn granting_write_for_the_run_lets_it_read_and_write_again_and_again(
        tool in prop::sample::select(vec!["write", "edit"]),
        count in 1usize..100,
    ) {
        let mut run = Run::new(5);
        run.grant(tool, Lasting::TheRun);
        prop_assert!((0..count).all(|_| run.take(Step::Write) && run.take(Step::Read)));
        prop_assert!(!run.take(Step::Email));
    }
}

#[rstest]
fn granting_write_for_one_step_lets_it_write_once_and_read_for_the_run(
    #[values("write", "edit")] tool: &str,
) {
    let mut run = Run::new(5);
    run.grant(tool, Lasting::OneStep);
    assert!(run.take(Step::Read));
    assert!(run.take(Step::Write));
    assert!(!run.take(Step::Write), "{tool}: one write only");
    assert!(run.take(Step::Read));
    assert!(!run.take(Step::Email));
}

#[test]
fn granting_email_for_one_step_lets_it_email_once() {
    let mut run = Run::new(5);
    run.grant("email", Lasting::OneStep);
    assert!(!run.take(Step::Read));
    assert!(!run.take(Step::Write));
    assert!(run.take(Step::Email));
    assert!(!run.take(Step::Email));
}

proptest! {
    #[test]
    fn granting_email_for_the_run_lets_it_email_again_and_again(count in 1usize..100) {
        let mut run = Run::new(5);
        run.grant("email", Lasting::TheRun);
        prop_assert!((0..count).all(|_| run.take(Step::Email)));
        prop_assert!(!run.take(Step::Read));
    }
}

#[test]
fn each_one_step_grant_is_good_for_one_step() {
    let mut run = Run::new(5);
    run.grant("email", Lasting::OneStep);
    run.grant("email", Lasting::OneStep);
    run.grant("write", Lasting::OneStep);
    assert!(run.take(Step::Email));
    assert!(run.take(Step::Email));
    assert!(!run.take(Step::Email));
    assert!(run.take(Step::Write));
    assert!(!run.take(Step::Write));
}

#[rstest]
fn granting_a_tool_the_core_does_not_know_grants_nothing(
    #[values(Step::Read, Step::Write, Step::Email)] step: Step,
) {
    let mut run = Run::new(5);
    run.grant("bash", Lasting::TheRun);
    run.grant("", Lasting::OneStep);
    assert!(!run.take(step), "{step:?}");
}

#[test]
fn a_refused_take_uses_up_nothing() {
    let mut run = Run::new(5);
    run.grant("email", Lasting::OneStep);
    assert!(!run.take(Step::Write));
    assert!(run.take(Step::Email));
}

#[rstest]
fn grant_once_grants_reading_for_the_run_and_one_write_for_what_it_is_bound_to(
    #[values("write", "edit")] tool: &str,
) {
    let mut run = Run::new(5);
    run.grant_once(tool, "/work/a.txt");
    assert!(run.take_for(Step::Read, "/work/other.txt"));
    assert!(run.take(Step::Read));
    assert!(!run.take_for(Step::Write, "/work/other.txt"), "{tool}");
    assert!(!run.take_for(Step::Write, ""), "{tool}");
    assert!(!run.take(Step::Write), "{tool}");
    assert!(run.take_for(Step::Write, "/work/a.txt"), "{tool}");
    assert!(!run.take_for(Step::Write, "/work/a.txt"), "{tool}: once");
    assert!(run.take_for(Step::Read, "/work/a.txt"));
}

#[rstest]
fn grant_once_for_read_grants_reading_for_the_run_and_nothing_else(
    #[values("/work/a.txt", "/work/b.txt", "")] what: &str,
) {
    let mut run = Run::new(5);
    run.grant_once("read", "/work/a.txt");
    assert!(run.take_for(Step::Read, what));
    assert!(!run.take_for(Step::Write, "/work/a.txt"));
}

#[test]
fn grant_once_for_email_grants_one_email_of_what_it_is_bound_to() {
    let mut run = Run::new(5);
    run.grant_once("email", "bob\nhi");
    assert!(!run.take_for(Step::Email, "eve\nhi"));
    assert!(!run.take_for(Step::Email, "bob\nhi!"));
    assert!(!run.take_for(Step::Email, "bob"));
    assert!(!run.take(Step::Email));
    assert!(!run.take_for(Step::Write, "bob\nhi"));
    assert!(run.take_for(Step::Email, "bob\nhi"));
    assert!(!run.take_for(Step::Email, "bob\nhi"));
}

proptest! {
    #[test]
    fn a_take_for_that_does_not_fit_uses_up_nothing(count in 1usize..20) {
        let mut run = Run::new(5);
        run.grant_once("email", "bob\nhi");
        prop_assert!((0..count).all(|_| !run.take_for(Step::Email, "eve\nhi")));
        prop_assert!(run.take_for(Step::Email, "bob\nhi"));
    }
}

#[test]
fn grant_once_bound_to_nothing_covers_any_one_step() {
    let mut run = Run::new(5);
    run.grant_once("email", "");
    assert!(run.take_for(Step::Email, "eve\nanything"));
    assert!(!run.take_for(Step::Email, "eve\nanything"));
}

#[test]
fn a_one_step_grant_from_grant_is_bound_to_nothing_and_covers_any_one_step() {
    let mut run = Run::new(5);
    run.grant("write", Lasting::OneStep);
    assert!(run.take_for(Step::Write, "/work/any.txt"));
    assert!(!run.take_for(Step::Write, "/work/any.txt"));
}

#[rstest]
fn a_grant_for_the_run_covers_whatever_the_step_is_on(
    #[values("/work/a.txt", "/work/b.txt", "", "bob\nhi")] what: &str,
) {
    let mut run = Run::new(5);
    run.grant("write", Lasting::TheRun);
    run.grant("email", Lasting::TheRun);
    assert!(run.take_for(Step::Write, what));
    assert!(run.take_for(Step::Email, what));
}

#[test]
fn a_grant_for_the_run_is_used_before_a_bound_one_which_stays() {
    let mut run = Run::new(5);
    run.grant_once("email", "bob\nhi");
    run.grant("email", Lasting::TheRun);
    assert!(run.take_for(Step::Email, "bob\nhi"));
    assert!(run.take_for(Step::Email, "eve\nyo"));
}

#[test]
fn two_bound_grants_are_each_good_for_their_own_thing_once() {
    let mut run = Run::new(5);
    run.grant_once("write", "/work/a.txt");
    run.grant_once("write", "/work/b.txt");
    run.grant_once("write", "/work/a.txt");
    assert!(run.take_for(Step::Write, "/work/b.txt"));
    assert!(!run.take_for(Step::Write, "/work/b.txt"));
    assert!(run.take_for(Step::Write, "/work/a.txt"));
    assert!(run.take_for(Step::Write, "/work/a.txt"));
    assert!(!run.take_for(Step::Write, "/work/a.txt"));
}

/// One move in the two property tests below: a grant, or a take.
#[derive(Clone, Debug)]
enum Op {
    Grant { tool: usize, thing: usize },
    Take { step: usize, thing: usize },
}

fn any_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0..5usize, 0..4usize).prop_map(|(tool, thing)| Op::Grant { tool, thing }),
        (0..3usize, 0..4usize).prop_map(|(step, thing)| Op::Take { step, thing }),
    ]
}

proptest! {
    #[test]
    fn take_for_never_succeeds_more_times_than_grants_were_given_for_that_thing(
        ops in prop::collection::vec(any_op(), 0..60),
    ) {
        let things = ["/work/a.txt", "/work/b.txt", "bob\nhi", "eve\nyo"];
        let tools = ["write", "edit", "email", "read", "bash"];
        let mut run = Run::new(1);
        // given[step][thing] and taken[step][thing], for write and email.
        let mut given = [[0_usize; 4]; 2];
        let mut taken = [[0_usize; 4]; 2];
        let mut reading = false;
        for op in ops {
            match op {
                Op::Grant { tool, thing } => {
                    run.grant_once(tools[tool], things[thing]);
                    reading |= steps_of(tools[tool]).contains(&Step::Read);
                    if steps_of(tools[tool]).contains(&Step::Write) {
                        given[0][thing] += 1;
                    }
                    if steps_of(tools[tool]).contains(&Step::Email) {
                        given[1][thing] += 1;
                    }
                }
                Op::Take { step, thing } => {
                    if step == 2 {
                        prop_assert_eq!(run.take_for(Step::Read, things[thing]), reading);
                    } else if run.take_for([Step::Write, Step::Email][step], things[thing]) {
                        taken[step][thing] += 1;
                    }
                }
            }
            for step in 0..2 {
                for thing in 0..things.len() {
                    prop_assert!(
                        taken[step][thing] <= given[step][thing],
                        "step {} on {} taken {} times on {} grants",
                        step,
                        things[thing],
                        taken[step][thing],
                        given[step][thing]
                    );
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn take_never_succeeds_more_times_than_one_step_grants_were_given(
        ops in prop::collection::vec(any_op(), 0..40),
    ) {
        let tools = ["read", "edit", "write", "email", "bash"];
        let mut run = Run::new(1);
        let mut given = [0_usize; 3];
        let mut taken = [0_usize; 3];
        for op in ops {
            match op {
                Op::Grant { tool, .. } => {
                    run.grant(tools[tool], Lasting::OneStep);
                    for (n, s) in STEPS.iter().enumerate() {
                        if steps_of(tools[tool]).contains(s) {
                            given[n] += 1;
                        }
                    }
                }
                Op::Take { step, .. } => {
                    if run.take(STEPS[step]) {
                        taken[step] += 1;
                    }
                }
            }
        }
        // Reading is granted for the run; the steps that change something
        // outside the run are counted one by one.
        for at in [1, 2] {
            prop_assert!(
                taken[at] <= given[at],
                "{:?} taken {} times on {} grants",
                STEPS[at],
                taken[at],
                given[at]
            );
        }
        if given[0] == 0 {
            prop_assert_eq!(taken[0], 0, "read with no grant");
        }
    }
}

#[test]
fn runs_new_has_no_run_and_the_host_down() {
    let runs = Runs::new();
    assert_eq!(runs.host, HostState::Down);
    assert!(runs.on(0).is_none());
    assert!(runs.has_room());
    assert_eq!(Runs::default(), runs);
}

#[test]
fn runs_start_records_a_run_with_no_grant() {
    let mut runs = Runs::new();
    assert!(runs.start(4));
    assert_eq!(runs.on(4), Some(&Run::new(4)));
    assert!(runs.on(5).is_none());
}

#[test]
fn runs_start_refuses_a_second_run_on_one_card_and_changes_nothing() {
    let mut runs = Runs::new();
    assert!(runs.start(4));
    runs.on_mut(4)
        .expect("the run is live")
        .grant("read", Lasting::TheRun);
    let before = runs.clone();
    assert!(!runs.start(4));
    assert_eq!(runs, before);
}

#[test]
fn runs_start_takes_characters_most_runs_and_refuses_one_more() {
    let mut runs = Runs::new();
    (0..CHARACTERS_MOST as u64).for_each(|card| {
        assert!(runs.has_room());
        assert!(runs.start(card));
    });
    assert!(!runs.has_room());
    let before = runs.clone();
    assert!(!runs.start(99));
    assert_eq!(runs, before);
    assert!(runs.on(99).is_none());
}

#[test]
fn runs_on_mut_changes_the_run_on_that_card_only() {
    let mut runs = Runs::new();
    assert!(runs.start(1));
    assert!(runs.start(2));
    runs.on_mut(1).expect("live").pending.push(pending(7));
    assert_eq!(runs.on(1).map(Run::state), Some(RunState::Asks));
    assert_eq!(runs.on(2).map(Run::state), Some(RunState::Working));
    assert!(runs.on_mut(3).is_none());
}

#[test]
fn runs_end_takes_the_run_away_and_makes_room() {
    let mut runs = Runs::new();
    assert!(runs.start(1));
    assert!(runs.start(2));
    let ended = runs.end(1).expect("the run was live");
    assert_eq!(ended.card, 1);
    assert!(runs.on(1).is_none());
    assert!(runs.has_room());
    assert!(runs.start(3));
}

#[test]
fn runs_end_of_a_card_with_no_run_is_none() {
    let mut runs = Runs::new();
    assert!(runs.start(1));
    assert!(runs.end(2).is_none());
    assert!(runs.end(1).is_some());
    assert!(runs.end(1).is_none(), "a run ends once");
}

#[test]
fn runs_end_all_takes_every_run_and_gives_their_cards() {
    let mut runs = Runs::new();
    runs.host = HostState::Up;
    assert!(runs.start(7));
    assert!(runs.start(3));
    assert_eq!(runs.end_all(), vec![7, 3]);
    assert!(runs.on(7).is_none());
    assert!(runs.on(3).is_none());
    assert!(runs.has_room());
    assert_eq!(runs.host, HostState::Up, "the host's state is its own");
    assert!(runs.end_all().is_empty());
}

/// What lives only while the wrapper runs, such as a run's grants, stays in memory
/// (`CORE-state`).
#[test]
fn a_grant_ends_with_its_run() {
    let mut runs = Runs::new();
    assert!(runs.start(1));
    runs.on_mut(1)
        .expect("live")
        .grant("write", Lasting::TheRun);
    runs.end(1);
    assert!(runs.start(1));
    assert!(!runs.on_mut(1).expect("live").take(Step::Read));
}

// ------------------------------------------------------ a run's bounds

use std::time::{Duration, SystemTime};
use thread_flow_service::runs::{REQUESTS_MOST, RUN_TIME_MOST};

const TOO_MANY: &str = "the run made more model requests than a run may";
const TOO_LONG: &str = "the run lasted longer than a run may";

fn t0() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_262_400)
}

/// One run, started at `t0` and so bounded in time.
fn timed() -> Runs {
    let mut runs = Runs::new();
    assert!(runs.start_at(1, t0()));
    runs
}

fn count(runs: &mut Runs, now: SystemTime) -> Option<&'static str> {
    runs.on_mut(1).expect("the run is live").count_request(now)
}

#[test]
fn the_bounds_on_one_run_are_the_documented_ones() {
    assert_eq!(REQUESTS_MOST, 100);
    assert_eq!(RUN_TIME_MOST, Duration::from_secs(30 * 60));
}

#[test]
fn count_request_takes_requests_most_requests_and_gives_a_reason_for_one_more() {
    let mut run = Run::new(1);
    (1..=REQUESTS_MOST).for_each(|request| {
        assert_eq!(run.count_request(t0()), None, "request {request}");
    });
    assert_eq!(run.count_request(t0()), Some(TOO_MANY));
}

#[test]
fn count_request_keeps_giving_the_reason_once_the_run_is_over_its_bound() {
    let mut run = Run::new(1);
    (0..REQUESTS_MOST).for_each(|_| {
        let _ = run.count_request(t0());
    });
    (0..50).for_each(|_| {
        assert_eq!(run.count_request(t0()), Some(TOO_MANY));
    });
}

#[test]
fn count_request_bounds_a_run_with_no_start_time_by_its_requests_only() {
    let mut run = Run::new(1);
    let much_later = t0() + RUN_TIME_MOST * 1000;
    (0..REQUESTS_MOST).for_each(|_| {
        assert_eq!(run.count_request(much_later), None);
    });
    let mut runs = Runs::new();
    assert!(runs.start(1));
    assert_eq!(count(&mut runs, much_later), None);
}

#[test]
fn count_request_takes_a_run_that_has_lasted_exactly_run_time_most() {
    let mut runs = timed();
    assert_eq!(count(&mut runs, t0()), None);
    assert_eq!(count(&mut runs, t0() + RUN_TIME_MOST), None);
}

#[test]
fn count_request_gives_a_reason_for_a_run_that_has_lasted_any_longer() {
    // The least step is a microsecond, which a time of every system keeps:
    // Windows counts a time in steps of 100 nanoseconds, so a nanosecond
    // added to one is no time at all.
    [
        Duration::from_micros(1),
        Duration::from_secs(1),
        RUN_TIME_MOST,
    ]
    .into_iter()
    .for_each(|over| {
        let mut runs = timed();
        assert_eq!(
            count(&mut runs, t0() + RUN_TIME_MOST + over),
            Some(TOO_LONG),
            "{over:?}"
        );
    });
}

#[test]
fn count_request_takes_a_clock_that_went_back_before_the_start() {
    let mut runs = timed();
    assert_eq!(count(&mut runs, t0() - Duration::from_secs(3600)), None);
}

#[test]
fn count_request_names_the_requests_first_when_both_bounds_are_passed() {
    let mut runs = timed();
    let late = t0() + RUN_TIME_MOST + Duration::from_secs(1);
    (0..REQUESTS_MOST).for_each(|_| {
        let _ = count(&mut runs, t0());
    });
    assert_eq!(count(&mut runs, late), Some(TOO_MANY));
}

#[test]
fn count_request_counts_a_request_that_was_refused_for_its_time() {
    let mut runs = timed();
    let late = t0() + RUN_TIME_MOST + Duration::from_secs(1);
    (0..REQUESTS_MOST).for_each(|_| {
        assert_eq!(count(&mut runs, late), Some(TOO_LONG));
    });
    assert_eq!(count(&mut runs, t0()), Some(TOO_MANY));
}

#[test]
fn count_request_on_one_run_leaves_another_runs_count_alone() {
    let mut runs = Runs::new();
    assert!(runs.start_at(1, t0()));
    assert!(runs.start_at(2, t0()));
    (0..=REQUESTS_MOST).for_each(|_| {
        let _ = count(&mut runs, t0());
    });
    assert_eq!(count(&mut runs, t0()), Some(TOO_MANY));
    assert_eq!(
        runs.on_mut(2).expect("live").count_request(t0()),
        None,
        "the other run has made one request"
    );
}

#[test]
fn runs_start_at_records_a_run_with_no_grant_and_nothing_waiting() {
    let mut runs = timed();
    let run = runs.on_mut(1).expect("the run is live");
    assert_eq!(run.card, 1);
    assert!(run.pending.is_empty());
    assert_eq!(run.state(), RunState::Working);
    STEPS.into_iter().for_each(|step| {
        assert!(!run.take(step));
    });
}

#[test]
fn runs_start_at_refuses_a_second_run_on_one_card_and_keeps_the_first_start_time() {
    let mut runs = timed();
    let before = runs.clone();
    assert!(!runs.start_at(1, t0() + RUN_TIME_MOST));
    assert_eq!(runs, before);
    assert_eq!(
        count(&mut runs, t0() + RUN_TIME_MOST + Duration::from_secs(1)),
        Some(TOO_LONG),
        "the time still runs from the first start"
    );
}

#[test]
fn runs_start_at_takes_characters_most_runs_and_refuses_one_more() {
    let mut runs = Runs::new();
    (0..CHARACTERS_MOST as u64).for_each(|card| {
        assert!(runs.start_at(card, t0()));
    });
    let before = runs.clone();
    assert!(!runs.start_at(99, t0()));
    assert_eq!(runs, before);
}

#[test]
fn runs_start_at_does_not_give_a_start_time_to_a_run_recorded_by_start() {
    let mut runs = Runs::new();
    assert!(runs.start(1));
    assert!(!runs.start_at(1, t0()));
    assert_eq!(count(&mut runs, t0() + RUN_TIME_MOST * 2), None);
}

#[test]
fn a_run_started_again_on_a_card_starts_its_bounds_again() {
    let mut runs = timed();
    (0..=REQUESTS_MOST).for_each(|_| {
        let _ = count(&mut runs, t0());
    });
    runs.end(1);
    let later = t0() + RUN_TIME_MOST * 3;
    assert!(runs.start_at(1, later));
    assert_eq!(count(&mut runs, later + RUN_TIME_MOST), None);
}

#[test]
fn count_request_never_passes_more_than_requests_most_whatever_the_times() {
    let mut seeded = Seeded::new(23);
    (0..100).for_each(|case| {
        let mut runs = timed();
        let mut passed = 0_u32;
        (0..(REQUESTS_MOST as usize * 2)).for_each(|_| {
            let now = t0() + Duration::from_secs(seeded.below(2400) as u64);
            let lasted = now.duration_since(t0()).unwrap_or_default();
            if count(&mut runs, now).is_none() {
                passed += 1;
                assert!(lasted <= RUN_TIME_MOST, "case {case}");
            }
        });
        assert!(passed <= REQUESTS_MOST, "case {case}: {passed} passed");
    });
}
