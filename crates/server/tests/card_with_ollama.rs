// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Making a card with a real model, served by Ollama on this device: the
//! core, the model host and its loop, the model door, and this repository as
//! the working folder. There is no app, no port, no stol, no key and no
//! cost. What the model does is its own, so a test says only what a person
//! must get whatever the model did on the way.
//!
//! ```sh
//! cargo nextest run -p thread-flow-server --test card_with_ollama \
//!   --run-ignored only --test-threads 1 --no-capture
//! ```
//!
//! or, without nextest:
//!
//! ```sh
//! cargo test -p thread-flow-server --test card_with_ollama -- \
//!   --ignored --test-threads 1 --nocapture
//! ```
//!
//! `THREAD_FLOW_OLLAMA_MODEL` names another model than [`ollama::MODEL`]. The
//! model must be pulled; a test that cannot reach it fails and says so.

#[path = "../../service/tests/common/mod.rs"]
mod common;
#[path = "common/mod.rs"]
mod device;
#[path = "common/ollama.rs"]
mod ollama;
#[path = "common/replay.rs"]
mod replay;

use ollama::{Bench, WAIT, WEAVE, coder};
use rstest::rstest;
use std::time::Instant;
use thread_flow_protocol::{CardView, Intent};
use thread_flow_service::core::Event;

/// A wish that names a rule and not a file, so a model is drawn to look round
/// the folder before it writes the card. A card maker that only looks is
/// stopped at its bound with no card.
const A_REAL_WISH: &str = "we should find a way to do without the settings dialog. as a rule the \
    app has no configuration and no technical fields";

/// Says `text` as the person and gives the card once the card maker has
/// ended its turn, with what it did on the way, printed and as words for
/// a failure.
fn card_from(bench: &mut Bench, text: &str) -> (CardView, String) {
    let began = Instant::now();
    let views = bench.core.handle(Event::Intent(Intent::Say {
        card: None,
        text: text.to_owned(),
        request: String::from("k1"),
    }));
    bench.hear(views);
    let mut card = bench.card();
    while card.draft.as_ref().is_some_and(|draft| draft.thinking) {
        let left = WAIT.saturating_sub(began.elapsed());
        let record = bench.records.recv_timeout(left).expect("the card in time");
        let views = bench.core.handle(Event::Host(record));
        bench.hear(views);
        card = bench.card();
    }
    let did = format!(
        "\n\"{text}\" ({}s)\n{}\ntold the person: {:?}\ncard: {:?}\nbrief: {}\nfirst: {:?}\ndraft: {:?}\n",
        began.elapsed().as_secs(),
        bench.steps(),
        bench.told,
        card.what,
        card.brief,
        card.first,
        card.draft,
    );
    println!("{did}");
    (card, did)
}

/// Whatever the model does on the way, the person ends with a card that is
/// ready, or with a question to answer, and is told of no failure.
#[rstest]
#[case::a_real_wish(A_REAL_WISH)]
#[case::one_that_needs_a_look("the card maker stops too early, find out why and fix it")]
#[case::a_vague_one("it is too slow")]
#[case::not_about_code("remind me to buy milk on the way home")]
#[ignore = "needs Ollama on this device, with the model pulled"]
fn a_sentence_becomes_a_ready_card_or_a_question(#[case] sentence: &str) {
    let (card, did) = card_from(
        &mut Bench::open("card-with-ollama", vec![coder()]),
        sentence,
    );

    let draft = card.draft.expect("a draft");
    assert!(draft.ready || draft.asking.is_some(), "neither: {did}");
    assert!(!draft.ready || !card.brief.is_empty(), "no brief: {did}");
    assert!(did.contains("told the person: []"), "a failure: {did}");
}

/// The card maker knows what the design loop is for: work that changes code
/// goes through it, and a chore does not.
#[rstest]
#[case::code(A_REAL_WISH, Some(WEAVE))]
#[case::a_chore("remind me to buy milk on the way home", None)]
#[ignore = "needs Ollama on this device, with the model pulled"]
fn a_card_goes_through_the_design_loop_when_it_changes_code(
    #[case] sentence: &str,
    #[case] weave: Option<&str>,
) {
    let (card, did) = card_from(
        &mut Bench::open("card-with-ollama", vec![coder()]),
        sentence,
    );

    let first = card.first.map(|first| first.weave);
    assert_eq!(first.as_deref(), weave, "{did}");
}
