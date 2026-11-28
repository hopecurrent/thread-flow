// SPDX-License-Identifier: LicenseRef-Proprietary
//! A tape's file: a start line, then one turn for each event, as JSON. The
//! tape itself is `thread_flow_service::tape::Tape`; this reads and writes the
//! file it lives in, and the deck that records or plays it is `TapeDeck`.
#![allow(dead_code)]
use std::path::Path;
use thread_flow_service::tape::Tape;

/// The tape a file keeps.
#[must_use]
pub fn read(file: &Path) -> Tape {
    let text = std::fs::read_to_string(file).expect("the tape");
    Tape::from_lines(&text).expect("the tape's lines read")
}

/// Writes the tape again. The write goes beside the tape and moves into
/// place, so a run that dies halfway leaves the tape it had. Answers whether
/// the tape changed.
pub fn write(tape: &Tape, file: &Path) -> bool {
    let text = tape.lines().expect("the tape's lines");
    let had = std::fs::read_to_string(file).unwrap_or_default();
    if had == text {
        return false;
    }
    let beside = file.with_extension("jsonl.new");
    std::fs::write(&beside, &text).expect("the tape is written beside");
    std::fs::rename(&beside, file).expect("the tape moves into place");
    true
}
