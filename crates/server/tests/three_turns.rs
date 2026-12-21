// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Three turns with the card maker character, on a real model served by
//! Ollama on this device: the core, the model host and its loop, the model
//! door, and this repository as the working folder. There is no app, no port,
//! no stol and no key.
//!
//! What the model says is its own, so the test asks only what a person must
//! get whatever the model did on the way: every one of the three turns ends
//! its run `done`, the person can read a reply after each, and one card's
//! session carries all three turns, so the later ones are said with the
//! earlier ones in view (`RUN-context`, `specs/11-weaves.md` section 2.9).
//!
//! The test is ignored, since it needs a GPU and a pulled model:
//!
//! ```sh
//! cargo test -p thread-flow-server --test three_turns -- \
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

use ollama::{Bench, WAIT, coder, writer};
use serde_json::Value;
use std::time::Instant;
use thread_flow_ports::host::{Ending, FromHost};
use thread_flow_protocol::{CardView, Intent, LineWriter, RunState};
use thread_flow_service::core::Event;
use thread_flow_service::{runs, sessions};

/// The three things the person says, in order, on one card: what thread-flow
/// is, what weaves are, and how a character works.
const TURNS: [&str; 3] = [
    "do you know what threadflow is",
    "what are weaves?",
    "how does a character work?",
];

/// What one turn gave the person.
struct Turn {
    /// How the card maker's run ended.
    ending: Ending,
    /// What the person can read back: the character's own words, or, when
    /// the run ended by shaping the card, the question it asked or the brief
    /// it wrote.
    response: String,
}

/// Says `text` as the person, on the card the first turn made, and waits
/// for the card maker's run to settle. What the person can read back and
/// how the run ended come back, with what it did on the way printed and
/// as words for a failure.
fn a_turn(bench: &mut Bench, turn: usize, text: &str) -> (Turn, String) {
    let began = Instant::now();
    let before = bench.entries().len();
    let views = bench.core.handle(Event::Intent(Intent::Say {
        card: (turn > 0).then_some(0),
        text: text.to_owned(),
        request: format!("k{turn}"),
    }));
    bench.hear(views);
    let mut ending = None;
    let mut card = bench.card();
    while card.draft.as_ref().is_some_and(|draft| draft.thinking) {
        let left = WAIT.saturating_sub(began.elapsed());
        let record = bench.records.recv_timeout(left).expect("the turn in time");
        if let FromHost::Settled {
            run, ending: how, ..
        } = &record
            && *run == runs::draft_id(0)
        {
            ending = Some(how.clone());
        }
        let views = bench.core.handle(Event::Host(record));
        bench.hear(views);
        card = bench.card();
    }
    let response = read_back(bench, before, &card);
    let did = format!(
        "\n turn {turn}: \"{text}\" ({}s)\n{}\ntold the person: {:?}\nended: {:?}\ncard: {:?}\nbrief: {}\nfirst: {:?}\ndraft: {:?}\nresponse: {response}\n",
        began.elapsed().as_secs(),
        bench.steps(),
        bench.told,
        ending,
        card.what,
        card.brief,
        card.first,
        card.draft,
    );
    println!("{did}");
    let done = Turn {
        ending: ending.expect("the card maker's run settled"),
        response,
    };
    (done, did)
}

/// What the person can read back after the entries past `before`: the
/// character's own words in the card's session, or, when its run ended by
/// shaping the card, the question it asked or the brief it wrote.
fn read_back(bench: &Bench, before: usize, card: &CardView) -> String {
    let said = words(bench, before);
    if !said.trim().is_empty() {
        return said;
    }
    let asking = card
        .draft
        .as_ref()
        .and_then(|draft| draft.asking.clone())
        .unwrap_or_default();
    if !asking.trim().is_empty() {
        return asking;
    }
    card.brief.clone()
}

/// The words the card maker wrote into the card's session past `before`.
fn words(bench: &Bench, before: usize) -> String {
    bench
        .entries()
        .into_iter()
        .skip(before)
        .filter_map(|entry| entry.get("message").cloned())
        .filter(|message| message["role"] == "assistant")
        .map(|message| words_of(&message))
        .collect::<Vec<String>>()
        .join("\n")
}

/// What the person said, in order, as the card's session keeps it.
fn asked(bench: &Bench) -> Vec<String> {
    bench
        .entries()
        .into_iter()
        .filter(|entry| entry["writtenBy"] == sessions::THE_PERSON)
        .filter_map(|entry| entry.get("message").cloned())
        .map(|message| words_of(&message))
        .collect()
}

/// Each reply the character wrote, as the card's log shows it.
fn replies(bench: &mut Bench) -> usize {
    bench
        .card()
        .log
        .iter()
        .filter(|line| line.writer == LineWriter::Character)
        .count()
}

/// The text of a message: the string it is, or the text parts it carries.
fn words_of(message: &Value) -> String {
    match message.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|part| part["type"] == "text")
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<&str>>()
            .join(""),
        _ => String::new(),
    }
}

/// Three turns on one card: each run ends `done`, the person can read a reply
/// after each, and the card's session keeps all three turns in order, so the
/// later turns are said with the earlier ones in view.
#[test]
#[ignore = "needs Ollama on this device, with the model pulled"]
fn three_turns_with_the_card_maker_keep_their_context() {
    let mut bench = Bench::open("three-turns", vec![coder(), writer()]);
    for (turn, text) in TURNS.iter().enumerate() {
        let (got, did) = a_turn(&mut bench, turn, text);
        assert!(
            matches!(got.ending, Ending::Done { .. }),
            "turn {turn} did not end done: {did}"
        );
        assert!(
            !got.response.trim().is_empty(),
            "turn {turn} answered with nothing: {did}"
        );
        // The run was the card maker's alone: no character is at work on the
        // card once it settles.
        assert_eq!(bench.card().run, RunState::Idle, "turn {turn}: {did}");
        assert!(did.contains("told the person: []"), "a failure: {did}");
    }

    // One card's session carries the three turns in the person's order, and
    // the character replied in it, so a later run reads the earlier ones.
    assert_eq!(
        asked(&bench),
        TURNS.map(str::to_owned),
        "the session's words"
    );
    assert!(
        replies(&mut bench) >= TURNS.len(),
        "{} replies for {} turns",
        replies(&mut bench),
        TURNS.len()
    );
}
