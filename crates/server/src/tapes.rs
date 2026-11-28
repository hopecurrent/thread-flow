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
use thread_flow_service::tape::{Start, Turn};

/// The folder of the tapes, in the data folder.
pub const TAPE_FOLDER: &str = "tapes";

/// The copy of the store a tape starts from, in its folder.
pub const START_STORE: &str = "start.sqlite";

/// The tape's lines, in its folder.
pub const TAPE_FILE: &str = "tape.jsonl";

/// One tape being kept.
#[derive(Debug)]
pub struct Recorder {
    file: Mutex<File>,
}

fn close_to_others(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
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
        fs::create_dir_all(&tapes)?;
        close_to_others(&tapes)?;
        let (number, folder) = next_folder(&tapes)?;
        fs::create_dir(&folder)?;
        close_to_others(&folder)?;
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
        let line = serde_json::to_string(turn).map_err(io::Error::other)?;
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        writeln!(file, "{line}")
    }
}
