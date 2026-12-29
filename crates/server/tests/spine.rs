// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The design-loop spine, as a test (`design/notes/2026-12-21-driving-the-app.md`,
//! section 4): one sentence, a card drafted with a weave, the card made ready,
//! the weave started, the record rested, a branch, the change landed, the
//! person accepted — asserted in order against a tape of a run.
//!
//! The tape is `tests/spine/design-loop.jsonl`. It is **a written fixture,
//! not a recording made on a desk**: no real design-loop run was reachable
//! here, so it was written by `crates/service/tests/design_loop_tape.rs` in
//! the repo's own style, as `A8` wrote `tests/tapes/weave-wait/tape.jsonl`.
//! The run it holds is the app's own code over taped ports — every call the
//! core made, with its answer — so a fresh core can play it back.
//!
//! It sits beside `tests/tapes/` rather than in it because `tapes.rs` replays
//! every `tests/tapes/*/tape.jsonl` through `TapeDeck::play`, which cannot
//! rebuild the registry a code card's folder lives in; this tape is played
//! here with that registry built beside it.
//!
//! Six steps are read as `cargo xtask story` reads them (`crates/xtask/src/story.rs`);
//! the two the story reader could not read until `A8` are read from the tape's
//! `weave.post` and `weave.read`.

mod common;

use common::tape::read;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use thread_flow_domain::resource::Source;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Location;
use thread_flow_protocol::Intent;
use thread_flow_service::core::{Core, Event, Settings};
use thread_flow_service::resources::{Folder, MergePolicy, Registry};
use thread_flow_service::tape::{Tape, TapeDeck, TapedWeave, Turn};

/// The spine's steps, in the order the design-loop story runs them
/// (`design/notes/2026-12-21-driving-the-app.md`, section 4).
const SPINE: [&str; 8] = [
    "said",
    "drafted",
    "ready",
    "weave-started",
    "record-rested",
    "branch",
    "landed",
    "accepted",
];

/// The tape of the design-loop run.
fn tape() -> Tape {
    read(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/spine/design-loop.jsonl"))
}

/// The one step a call shows, when it shows one.
fn step_of_call(call: &str, args: &Value) -> Option<&'static str> {
    match call {
        "store.append" => {
            let change = args.get("change")?;
            if change.get("retitle").is_some() || change.get("brief").is_some() {
                Some("drafted")
            } else if change
                .get("make")
                .and_then(|made| made.get("mv"))
                .and_then(Value::as_str)
                == Some("accept")
            {
                // The person's accept is read from the change it writes, not
                // the intent, so it follows the landing the accept makes.
                Some("accepted")
            } else if change.get("make").is_some() || change.get("give-to").is_some() {
                Some("ready")
            } else {
                None
            }
        }
        "store.keep-setting" => args
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| name.starts_with("weave-first-"))
            .map(|_| "drafted"),
        "weave.post" => Some("weave-started"),
        "weave.read" => Some("record-rested"),
        "forge.push" => Some("branch"),
        "forge.merge" | "source.land" | "source.discard" => Some("landed"),
        _ => None,
    }
}

/// The one step an event shows, when it shows one.
fn step_of_event(event: &Event) -> Option<&'static str> {
    match event {
        Event::Intent(Intent::Say { .. }) => Some("said"),
        _ => None,
    }
}

/// The spine's steps a tape holds, each named the first time it is seen, in
/// the order the tape gives them.
fn spine(turns: &[Turn]) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = Vec::new();
    let mut push = |step: Option<&'static str>| {
        if let Some(step) = step
            && !found.contains(&step)
        {
            found.push(step);
        }
    };
    for turn in turns {
        push(step_of_event(&turn.event));
        for call in &turn.calls {
            push(step_of_call(&call.call, &call.args));
        }
    }
    found
}

/// The tape's place root, as the tape's own calls write it: a card's place
/// is `<place root>/<card>`, named under the folder port. The settings view
/// no longer carries the folder, so the tape's own record is where its
/// places are read from.
fn place_root(tape: &Tape) -> String {
    for turn in &tape.turns {
        for call in &turn.calls {
            if !matches!(
                call.call.as_str(),
                "forge.open" | "runner.start" | "host.send"
            ) {
                continue;
            }
            let place = call
                .answer
                .get("ok")
                .and_then(|ok| ok.get("root"))
                .or_else(|| call.args.get("folder"))
                .or_else(|| call.args.get("cwd"))
                .and_then(Value::as_str);
            if let Some(place) = place
                && let Some(root) = std::path::Path::new(place).parent()
                && !root.as_os_str().is_empty()
            {
                return root.display().to_string();
            }
        }
    }
    panic!("the tape holds no place");
}

/// The folder the replay builds, in a folder of this test's own: a tape's
/// start does not carry the registry, so a code card's folder is rebuilt
/// here, and every call through the folder port is still answered from the
/// tape.
fn replay_folder() -> (Folder, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("tf-spine-replay-{}", std::process::id()));
    let repo = root.join("repo");
    let places = root.join("places");
    std::fs::create_dir_all(&repo).expect("the folder");
    std::fs::create_dir_all(&places).expect("the place root");
    let folder = Folder::new(
        "repo",
        "Repo",
        Location::local(&repo),
        None,
        "main",
        vec![String::from("true")],
        Some(Location::local(&places)),
        MergePolicy::Person,
        Source::User,
    )
    .expect("the folder");
    (folder, repo, places)
}

/// Plays `tape` into a fresh core, every port answered from the tape, over a
/// one-folder registry built beside the replay.
fn play(tape: &Tape) -> Vec<Turn> {
    let (folder, _, _) = replay_folder();
    let mut store = MemoryStore::new();
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("a registry");
    registry
        .add_folder(&mut store, folder, SystemTime::UNIX_EPOCH)
        .expect("the folder registers");
    let mut settings = Settings::from(&tape.start.settings);
    settings.registry = Arc::new(Mutex::new(registry));

    let deck = TapeDeck::replaying(&tape.turns);
    let ports = deck.replaying_ports(Box::new(MemoryStore::new()), tape.start.doers);
    let mut core = Core::new(ports, settings);
    core.set_weave(Box::new(TapedWeave::new(deck.clone(), None)));
    tape.turns
        .iter()
        .map(|turn| deck.handle(&mut core, turn.event.clone()))
        .collect()
}

/// A run's outcomes as text, with each path in `marks` written as its mark:
/// the folder is rebuilt beside a replay, so its path is the one thing that
/// differs, and both sides' paths are marked in both.
fn outcomes(turns: &[Turn], marks: &[(String, &str)]) -> String {
    let all: Vec<Value> = turns.iter().map(Turn::outcome).collect();
    let mut text = serde_json::to_string(&all).expect("the outcomes are JSON");
    for (path, mark) in marks {
        // A path is written in the JSON with its separators escaped, so the
        // mark is made on the escaped form.
        let escaped = serde_json::to_string(path)
            .expect("a path is JSON")
            .trim_matches('"')
            .to_owned();
        text = text.replace(&escaped, mark);
    }
    text
}

/// The design-loop run's tape holds the eight steps of the spine, in order.
#[test]
fn the_design_loop_tape_holds_the_eight_spine_steps_in_order() {
    let tape = tape();

    // The tape plays back: a fresh core over a copy of the store it started
    // from, every other port answered from the tape, makes the same changes
    // and gives the same views, turn by turn (`crates/server/tests/tapes.rs`).
    let played = play(&tape);
    let (_, replay_path, replay_places) = replay_folder();
    let tape_places = place_root(&tape);
    let marks = [
        (replay_path.display().to_string(), "<folder>"),
        (replay_places.display().to_string(), "<places>"),
        (tape_places, "<places>"),
    ];
    let (mine, theirs) = (outcomes(&played, &marks), outcomes(&tape.turns, &marks));
    // A diff of two whole runs is unreadable, so the first turn that differs
    // is named.
    let at = mine
        .char_indices()
        .zip(theirs.chars())
        .find(|((_, a), b)| a != b)
        .map(|((i, _), _)| i)
        .unwrap_or(mine.len().min(theirs.len()));
    assert!(
        mine == theirs,
        "the tape does not play back at {at}:\n mine: {}\n them: {}",
        &mine[at.saturating_sub(120)..(at + 120).min(mine.len())],
        &theirs[at.saturating_sub(120)..(at + 120).min(theirs.len())]
    );

    assert_eq!(spine(&tape.turns), SPINE);
}
