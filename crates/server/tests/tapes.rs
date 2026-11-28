// SPDX-License-Identifier: Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The tapes kept from the program's own runs (`cargo xtask keep-tape`), each
//! played into a fresh core over a copy of the store it started from, with
//! every other port answered from the tape. The core must make the same
//! changes and give the same views, faults and alarms, turn by turn: a
//! session a person had stays a regression test of the whole core.

mod common;

use common::Scratch;
use common::tape::{read, write};
use rstest::rstest;
use std::path::{Path, PathBuf};
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_service::tape::{Tape, TapeDeck};

#[rstest]
fn each_kept_tape_replays_to_the_same_outcome(#[files("tests/tapes/*/tape.jsonl")] file: PathBuf) {
    let tape = read(&file);
    let scratch = Scratch::new("tape-replay");
    let store_file = scratch.join("thread-flow.sqlite");
    let kept = file.with_file_name("start.sqlite");
    if kept.exists() {
        std::fs::copy(&kept, &store_file).expect("the starting store");
    }
    let store = SqliteStore::open(&store_file).expect("the store opens");
    let played = Tape::of(
        tape.start.clone(),
        TapeDeck::play(&tape.start, Box::new(store), &tape.turns),
    );
    // A core that changed on purpose writes the tape again, so the session it
    // kept says what this core now does; a core that changed by accident fails
    // here and a person reads the diff. The env var is named for the tool's own habit.
    if std::env::var_os("THREAD_FLOW_WRITE_TAPES").is_some() {
        if write(&played, &file) {
            eprintln!("wrote {}", file.display());
        }
        return;
    }
    assert_eq!(
        played.outcomes().expect("the played outcomes"),
        tape.outcomes().expect("the recorded outcomes")
    );
}

#[test]
fn a_tape_written_back_reads_as_the_lines_it_wrote() {
    let scratch = Scratch::new("tape-write");
    let file = scratch.join("tape.jsonl");
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tapes/first-session/tape.jsonl");
    let tape = read(&kept);
    assert!(write(&tape, &file), "the new file changed");
    assert_eq!(
        std::fs::read_to_string(&file).expect("the tape"),
        tape.lines().expect("the tape's lines")
    );
    assert_eq!(read(&file), tape);
    assert!(!write(&tape, &file), "the same tape is unchanged");
}
