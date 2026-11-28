// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What model requests used (`src/usage.rs`): money in millionths of a
//! dollar, how a cost was found, the sums, and the text the store keeps.

use proptest::prelude::*;
use rstest::rstest;
use thread_flow_domain::usage::{BadUse, MicroUsd, ModelUse, Priced, Usage};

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

#[test]
fn the_text_has_one_field_on_each_line() {
    assert_eq!(
        sample().to_text(),
        "model openrouter/deepseek/deepseek-v4.1-flash-1017\n\
         served_by Particle AI\n\
         tier flex\n\
         requests 1\n\
         ms 50\n\
         input_tokens 10\n\
         output_tokens 20\n\
         cached_input_tokens 3\n\
         reasoning_tokens 4\n\
         cost_micro_usd 100\n\
         estimated_micro_usd 40\n\
         unpriced 1\n"
    );
}

#[test]
fn the_text_reads_back_as_the_same_use() {
    assert_eq!(ModelUse::from_text(&sample().to_text()), Ok(sample()));
}

#[test]
fn a_use_with_no_serving_provider_and_no_tier_reads_back_without_them() {
    let used = ModelUse {
        served_by: None,
        tier: None,
        ..sample()
    };

    assert_eq!(ModelUse::from_text(&used.to_text()), Ok(used));
}

#[test]
fn a_line_the_reader_does_not_know_is_skipped() {
    let text = format!("{}region us\n", sample().to_text());

    assert_eq!(ModelUse::from_text(&text), Ok(sample()));
}

#[test]
fn a_count_that_is_absent_reads_as_zero() {
    let read = ModelUse::from_text("model a/b\nrequests 3\n");

    assert_eq!(
        read.map(|used| used.usage),
        Ok(Usage {
            requests: 3,
            ..Usage::default()
        })
    );
}

#[rstest]
#[case::empty("", BadUse::NoModel)]
#[case::no_model_line("requests 1\n", BadUse::NoModel)]
#[case::a_word_for_a_count(
    "model a/b\nrequests many\n",
    BadUse::NotACount(String::from("requests"))
)]
#[case::a_count_below_zero(
    "model a/b\ncost_micro_usd -5\n",
    BadUse::NotACount(String::from("cost_micro_usd"))
)]
fn text_that_cannot_be_read_says_why(#[case] text: &str, #[case] why: BadUse) {
    assert_eq!(ModelUse::from_text(text), Err(why));
}

#[test]
fn a_line_break_in_a_name_becomes_a_space() {
    let used = ModelUse {
        model: String::from("a/b\nrequests 9"),
        ..ModelUse::default()
    };

    let read = ModelUse::from_text(&used.to_text());

    assert_eq!(
        read.map(|used| used.model),
        Ok(String::from("a/b requests 9"))
    );
}

proptest! {
    #[test]
    fn any_use_reads_back_from_its_text(
        model in "[^\\r\\n]{1,40}",
        served_by in proptest::option::of("[^\\r\\n]{0,40}"),
        tier in proptest::option::of("[^\\r\\n]{0,20}"),
        ms in any::<u64>(),
        counts in proptest::array::uniform8(any::<u64>()),
    ) {
        let [requests, input_tokens, output_tokens, cached_input_tokens, reasoning_tokens, cost, estimated, unpriced] = counts;
        let used = ModelUse {
            model,
            served_by,
            tier,
            usage: Usage {
                requests,
                ms,
                input_tokens,
                output_tokens,
                cached_input_tokens,
                reasoning_tokens,
                cost: MicroUsd::new(cost),
                estimated: MicroUsd::new(estimated),
                unpriced,
            },
        };

        prop_assert_eq!(ModelUse::from_text(&used.to_text()), Ok(used));
    }
}
