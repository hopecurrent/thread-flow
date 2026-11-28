// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The fake (`src/fake.rs`): the contract every adapter keeps, and what only
//! the fake does.

mod common;

use common::{call, contract, turn};
use std::sync::Arc;
use thread_flow_inference::{Failed, FakeProviders, Providers, Stop};

#[test]
fn the_fake_keeps_the_contract_every_adapter_keeps() {
    contract(
        &FakeProviders::answering(vec![turn("ok"), turn("ok")]),
        call(),
    );
}

#[test]
fn a_call_the_fake_cannot_answer_ends_failed_with_words() {
    let fake = FakeProviders::new();
    let got = futures::executor::block_on(fake.call(call(), Stop::new()));
    let why = got.expect_err("a failure");
    assert_eq!(why.why(), "the fake has no answer scripted for this call");
}

#[test]
fn the_fake_logs_every_call_it_gets_in_order() {
    let fake = FakeProviders::answering(vec![turn("one"), turn("two")]);
    let mut second = call();
    second.messages.push(thread_flow_inference::Message::text(
        thread_flow_inference::Role::Person,
        "and again",
    ));
    futures::executor::block_on(async {
        fake.call(call(), Stop::new()).await.expect("a turn");
        fake.call(second.clone(), Stop::new())
            .await
            .expect("a turn");
    });
    assert_eq!(fake.calls(), vec![call(), second]);
}

#[test]
fn the_fake_answers_many_calls_from_one_script() {
    let fake = Arc::new(FakeProviders::answering(vec![turn("one"), turn("two")]));
    let texts: Vec<String> = futures::executor::block_on(async {
        let mut texts = Vec::new();
        for _ in 0..2 {
            let got = Arc::clone(&fake)
                .call(call(), Stop::new())
                .await
                .expect("a turn");
            texts.push(got.text.unwrap_or_default());
        }
        texts
    });
    assert_eq!(texts, ["one", "two"]);
}

#[test]
fn a_fake_that_runs_out_of_script_is_a_failure_it_can_name() {
    let fake = FakeProviders::answering(vec![turn("only one")]);
    futures::executor::block_on(fake.call(call(), Stop::new())).expect("the scripted turn");
    let got = futures::executor::block_on(fake.call(call(), Stop::new()));
    assert!(matches!(got, Err(Failed::Fatal(_))));
}
