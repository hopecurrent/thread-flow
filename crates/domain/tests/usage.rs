// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What model requests used (`src/usage.rs`): money in millionths of a
//! dollar, how a cost was found, the sums, and a day's total.

use rstest::rstest;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thread_flow_domain::usage::{
    CallEnd, Caller, MicroUsd, ModelCall, ModelUse, Priced, Usage, fold, kept_from, today,
};

fn full(n: u64) -> Usage {
    Usage {
        requests: n,
        ms: n * 50,
        input_tokens: n * 10,
        output_tokens: n * 20,
        cached_input_tokens: n * 3,
        reasoning_tokens: n * 4,
        cost: MicroUsd::new(n * 100),
        estimated: MicroUsd::new(n * 40),
        unpriced: n,
    }
}

fn sample() -> ModelUse {
    ModelUse {
        model: String::from("openrouter/deepseek/deepseek-v4.1-flash-1017"),
        served_by: Some(String::from("Particle AI")),
        tier: Some(String::from("flex")),
        usage: full(1),
    }
}

#[rstest]
#[case::nothing(0.0, 0)]
#[case::a_small_part_of_a_cent(0.000_123, 123)]
#[case::dollars(1.5, 1_500_000)]
#[case::under_half_a_millionth_rounds_down(0.000_000_4, 0)]
#[case::half_a_millionth_rounds_up(0.000_000_5, 1)]
fn an_amount_in_dollars_is_kept_to_the_nearest_millionth(#[case] usd: f64, #[case] micros: u64) {
    assert_eq!(MicroUsd::from_usd(usd), Some(MicroUsd::new(micros)));
}

#[rstest]
#[case::below_zero(-0.01)]
#[case::not_a_number(f64::NAN)]
#[case::infinite(f64::INFINITY)]
fn an_amount_that_is_not_money_is_refused(#[case] usd: f64) {
    assert_eq!(MicroUsd::from_usd(usd), None);
}

#[test]
fn an_amount_past_the_largest_is_the_largest() {
    assert_eq!(MicroUsd::from_usd(1e30), Some(MicroUsd::new(u64::MAX)));
}

#[rstest]
#[case::nothing(0, "$0.000000")]
#[case::a_small_part_of_a_cent(1_234, "$0.001234")]
#[case::dollars(2_500_000, "$2.500000")]
fn an_amount_shows_as_dollars_with_six_places(#[case] micros: u64, #[case] shown: &str) {
    assert_eq!(MicroUsd::new(micros).to_string(), shown);
}

#[test]
fn a_sum_of_amounts_stops_at_the_largest() {
    assert_eq!(
        MicroUsd::new(u64::MAX).saturating_add(MicroUsd::new(1)),
        MicroUsd::new(u64::MAX)
    );
}

#[rstest]
#[case::billed(Priced::Billed(MicroUsd::new(42)), 42, 0, 0)]
#[case::listed(Priced::Listed(MicroUsd::new(42)), 42, 42, 0)]
#[case::unknown(Priced::Unknown, 0, 0, 1)]
fn one_request_counts_its_cost_as_it_was_found(
    #[case] priced: Priced,
    #[case] cost: u64,
    #[case] estimated: u64,
    #[case] unpriced: u64,
) {
    assert_eq!(
        Usage::one(priced),
        Usage {
            requests: 1,
            cost: MicroUsd::new(cost),
            estimated: MicroUsd::new(estimated),
            unpriced,
            ..Usage::default()
        }
    );
}

#[rstest]
#[case::all_billed(Usage::one(Priced::Billed(MicroUsd::new(5))), true)]
#[case::an_estimate(Usage::one(Priced::Listed(MicroUsd::new(5))), false)]
#[case::an_unknown(Usage::one(Priced::Unknown), false)]
#[case::nothing(Usage::default(), true)]
fn a_total_says_whether_every_cost_in_it_is_a_bill(#[case] usage: Usage, #[case] billed: bool) {
    assert_eq!(usage.all_billed(), billed);
}

#[test]
fn adding_usage_sums_every_count() {
    let mut usage = full(1);

    usage.add(&full(2));

    assert_eq!(usage, full(3));
}

#[test]
fn adding_usage_stops_each_count_at_the_largest() {
    let largest = Usage {
        input_tokens: u64::MAX,
        cost: MicroUsd::new(u64::MAX),
        ..Usage::default()
    };
    let mut usage = largest;

    usage.add(&largest);

    assert_eq!(usage, largest);
}

/// `hours` after the start of 2026-12-14, UTC.
fn at(hours: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_797_206_400 + hours * 3600)
}

fn call(at: SystemTime, micros: u64) -> ModelCall {
    ModelCall {
        at,
        caller: Caller::Weave {
            weave: String::from("loop"),
            record: String::from("17"),
        },
        used: ModelUse {
            model: String::from("openrouter/a/b"),
            usage: Usage::one(Priced::Billed(MicroUsd::new(micros))),
            ..ModelUse::default()
        },
        ended: CallEnd::Answered,
    }
}

fn total(at: SystemTime, requests: u64, micros: u64) -> ModelCall {
    ModelCall {
        at,
        caller: Caller::Day,
        used: ModelUse {
            usage: Usage {
                requests,
                cost: MicroUsd::new(micros),
                ..Usage::default()
            },
            ..ModelUse::default()
        },
        ended: CallEnd::Answered,
    }
}

/// One total for each UTC day, oldest first (`TASK-calls`).
#[test]
fn calls_fold_into_one_total_a_day() {
    let calls = [call(at(30), 4), call(at(1), 1), call(at(23), 2)];

    assert_eq!(fold(&calls), vec![total(at(0), 2, 3), total(at(24), 1, 4)]);
}

#[test]
fn a_day_folded_again_with_a_late_call_holds_both() {
    let mut calls = fold(&[call(at(1), 1), call(at(2), 2)]);
    calls.push(call(at(3), 4));

    assert_eq!(fold(&calls), vec![total(at(0), 3, 7)]);
}

#[test]
fn a_day_starts_at_midnight_utc() {
    assert_eq!((today(at(0)), today(at(23))), (at(0), at(0)));
}

#[test]
fn a_call_is_kept_by_itself_for_ninety_whole_days() {
    assert_eq!(kept_from(at(90 * 24 + 5)), at(0));
}

#[test]
fn near_the_epoch_every_call_is_kept() {
    assert_eq!(kept_from(UNIX_EPOCH + Duration::from_secs(9)), UNIX_EPOCH);
}
