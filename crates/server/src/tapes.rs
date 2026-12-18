// SPDX-License-Identifier: LicenseRef-Proprietary
//! The core's tapes, kept when the program starts with `--tape`: each start
//! is one folder under `tapes/` in the data folder, numbered on from the
//! tapes already there. It holds the store as it stood when the core
//! started, `start.sqlite`, and `tape.jsonl`: a first line with what the core
//! started with, then one line for each event the core took
//! (`thread_flow_service::tape`). A test replays a tape kept from it
//! (`cargo xtask keep-tape`). A tape holds what the person and the models
//! wrote, so its folder opens to the person's account alone.

use crate::log::PROGRAM;
use crate::trace::wrote;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use thread_flow_ports::host::FromHost;
use thread_flow_service::core::Event;
use thread_flow_service::tape::{Start, Turn};
use thread_flow_system::{make_new_private_folder, make_private_folder};

/// The folder of the tapes, in the data folder.
pub const TAPE_FOLDER: &str = "tapes";

/// The copy of the store a tape starts from, in its folder.
pub const START_STORE: &str = "start.sqlite";

/// The tape's lines, in its folder.
pub const TAPE_FILE: &str = "tape.jsonl";

/// Whether a tape keeps `turn`: every turn but the words a request has
/// written so far, which come as often as the provider writes and never alike
/// twice (`RUN-partial`).
#[must_use]
pub fn kept(turn: &Turn) -> bool {
    !matches!(turn.event, Event::Host(FromHost::Partial { .. }))
}

/// One tape being kept.
#[derive(Debug)]
pub struct Recorder {
    file: Mutex<File>,
}

/// The next tape's folder under `tapes`, numbered on from those there.
fn next_folder(tapes: &Path) -> io::Result<(u64, PathBuf)> {
    let mut last = 0;
    for entry in fs::read_dir(tapes)? {
        let name = entry?.file_name();
        last = last.max(
            name.to_str()
                .and_then(|name| name.parse().ok())
                .unwrap_or(0),
        );
    }
    let number = last + 1;
    Ok((number, tapes.join(format!("{number:06}"))))
}

impl Recorder {
    /// Starts a tape in `data`'s tapes: a copy of the store at `store`, when
    /// there is one, and the first line, `start`. The log says which tape.
    ///
    /// # Errors
    ///
    /// When the device refuses a folder or a file.
    pub fn begin(data: &Path, store: &Path, start: &Start) -> io::Result<Recorder> {
        let tapes = data.join(TAPE_FOLDER);
        make_private_folder(&tapes)?;
        let (number, folder) = next_folder(&tapes)?;
        // A folder made there by another start since it was numbered is
        // that start's tape, never taken over.
        make_new_private_folder(&folder)?;
        if store.exists() {
            fs::copy(store, folder.join(START_STORE))?;
        }
        let mut file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(folder.join(TAPE_FILE))?;
        let line = serde_json::to_string(start).map_err(io::Error::other)?;
        writeln!(file, "{line}")?;
        wrote!(info, target: PROGRAM, event = "tape.started", tape = number);
        Ok(Recorder {
            file: Mutex::new(file),
        })
    }

    /// Adds one turn to the tape.
    ///
    /// # Errors
    ///
    /// When the device refuses the write.
    pub fn keep(&self, turn: &Turn) -> io::Result<()> {
        if !kept(turn) {
            return Ok(());
        }
        let line = serde_json::to_string(turn).map_err(io::Error::other)?;
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        writeln!(file, "{line}")
    }
}
