// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The weave port's contract suite, checked itself (`specs/11-weaves.md`,
//! `WEAVE-contract`): each of its checks fails over a port that refuses
//! every call, so a check that came to check nothing shows here.

use rstest::rstest;
use thread_flow_ports::WeaveError;
use thread_flow_ports::weave::{Fields, Health, Post, Reason, Record, Running, Weave};
use thread_flow_testkit::weave_contract::{self, Bench};

/// A port that refuses every call, whatever trouble it is put in.
struct Refuses;

fn refused<T>() -> Result<T, WeaveError> {
    Err(WeaveError::new(Reason::Refused, "this port refuses"))
}

impl Weave for Refuses {
    fn health(&self, _: &Running) -> Result<Health, WeaveError> {
        refused()
    }

    fn weave(&self, _: &Running) -> Result<Vec<u8>, WeaveError> {
        refused()
    }

    fn post(&self, _: &Running, _: &Post) -> Result<String, WeaveError> {
        refused()
    }

    fn record(&self, _: &Running, _: &str) -> Result<Record, WeaveError> {
        refused()
    }

    fn records(&self, _: &Running, _: &str) -> Result<Vec<Record>, WeaveError> {
        refused()
    }

    fn patch(&self, _: &Running, _: &str, _: &Fields) -> Result<Record, WeaveError> {
        refused()
    }
}

impl Bench for Refuses {
    fn port(&self) -> &dyn Weave {
        self
    }

    fn at(&self) -> Running {
        Running::at("http://weave.invalid", None)
    }

    fn trouble(&self, _: Reason) {}

    fn calm(&self) {}
}

/// `WEAVE-contract`: no check of the suite passes a port that refuses every
/// call.
#[rstest]
#[case(weave_contract::weave_calls_health_says_what_runs)]
#[case(weave_contract::weave_calls_health_needs_no_token)]
#[case(weave_contract::weave_calls_the_weave_is_answered_as_written)]
#[case(weave_contract::weave_calls_a_post_is_held_at_the_start_and_a_get_answers_it)]
#[case(weave_contract::weave_calls_a_post_to_a_named_state_is_held_there)]
#[case(weave_contract::weave_calls_a_patch_answers_the_record_as_it_stands_after)]
#[case(weave_contract::weave_calls_the_records_of_one_state_come_in_the_order_first_held)]
#[case(weave_contract::weave_key_a_repeated_key_answers_the_same_id_and_makes_no_second_record)]
#[case(weave_contract::weave_key_another_key_makes_another_record)]
#[case(weave_contract::weave_error_an_id_not_held_is_not_held)]
#[case(weave_contract::weave_error_a_state_the_weave_does_not_have_is_no_such_state)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_no_token)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_unreachable)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_timed_out)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_unauthorized)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_not_held)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_no_such_state)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_busy)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_refused)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_too_large)]
#[case(weave_contract::weave_error_in_trouble_a_call_fails_as_unreadable)]
#[case(weave_contract::weave_timeout_a_call_with_no_answer_fails_and_the_caller_goes_on)]
#[case(weave_contract::weave_bounds_a_post_over_a_size_is_too_large_and_nothing_is_kept)]
#[case(weave_contract::weave_bounds_a_patch_or_an_id_over_its_size_is_too_large)]
#[case(weave_contract::weave_bounds_a_states_name_over_its_size_is_too_large)]
#[case(weave_contract::weave_bounds_the_records_of_one_state_are_at_most_a_thousand)]
#[case(weave_contract::weave_bounds_an_answer_over_its_size_is_too_large)]
#[should_panic(expected = "")]
fn weave_contract_a_check_fails_a_port_that_refuses_every_call(#[case] check: fn(&dyn Bench)) {
    check(&Refuses);
}
