// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Baselines of the core: each scenario in `tests/scenarios/` is a list of
//! events, played into a core over the fakes with every port taped. The tape,
//! every call through a port with its answer and every view, fault, and alarm,
//! is kept as a snapshot, so any change in what the core decides, writes,
//! prompts or shows is a diff a person reviews (`cargo insta review`).

use rstest::rstest;
use std::path::{Path, PathBuf};
use thread_flow_persistence::MemoryStore;
use thread_flow_service::core::Core;
use thread_flow_service::tape::{Start, Tape, TapeDeck, TapedSettings, Turn};
use thread_flow_testkit::scenario::Scenario;

/// The scenario played into a core over the fakes, a turn for each event,
/// with what the core started with.
fn play(scenario: &Scenario) -> (Start, Vec<Turn>) {
    let tape = TapeDeck::recording();
    let settings = scenario.settings();
    let start = Start {
        settings: TapedSettings::from(&settings),
        doers: 0,
    };
    let mut core = Core::new(tape.recording_ports(scenario.fake_ports()), settings);
    let turns = scenario
        .events
        .iter()
        .map(|event| tape.handle(&mut core, event.clone()))
        .collect();
    (start, turns)
}

fn scenario(file: &Path) -> Scenario {
    Scenario::read(file).expect("the scenario reads")
}

#[rstest]
fn the_core_plays_each_scenario_as_kept(#[files("tests/scenarios/*.json")] file: PathBuf) {
    let name = file
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("a name");
    let (_, turns) = play(&scenario(&file));
    insta::with_settings!({ snapshot_path => Path::new("scenarios").join("baselines"), prepend_module_to_snapshot => false }, {
        insta::assert_json_snapshot!(name, turns);
    });
}

#[rstest]
fn each_scenario_replays_from_its_tape_to_the_same_outcome(
    #[files("tests/scenarios/*.json")] file: PathBuf,
) {
    let (start, recorded) = play(&scenario(&file));
    let replayed = TapeDeck::play(&start, Box::new(MemoryStore::new()), &recorded);
    let outcomes = |turns: &[Turn]| turns.iter().map(Turn::outcome).collect::<Vec<_>>();
    assert_eq!(outcomes(&replayed), outcomes(&recorded));
}

#[test]
fn a_tape_written_as_lines_reads_back_the_same() {
    let (start, turns) = play(&scenario(Path::new("tests/scenarios/character-run.json")));
    let tape = Tape::of(start, turns);
    let lines = tape.lines().expect("the tape's lines");
    assert_eq!(Tape::from_lines(&lines).expect("the tape reads"), tape);
    let outcomes = tape.outcomes().expect("the tape's outcomes");
    assert!(outcomes.starts_with('['), "{outcomes}");
}
