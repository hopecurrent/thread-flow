// SPDX-License-Identifier: LicenseRef-Proprietary
//! The program's own check of a weave a character proposes, before the
//! person is asked: `stol check` on the weave's file, by the binary of the
//! pinned release when it is kept on this device (`WEAVE-propose-check`,
//! `specs/11-weaves.md`). The model's words decide nothing here.

use crate::runner::{KEPT, drain, tail, wait};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use thread_flow_system::Tree;

/// The longest one check of a weave's file may take; `stol` is then
/// stopped, and the call fails.
pub const CHECK_LIMIT: Duration = Duration::from_secs(10);

/// What a stol on Windows needs beside [`KEPT`] to start at all.
const SYSTEM: [&str; 1] = ["SYSTEMROOT"];

/// The `stol` this device keeps for the pinned release: where its binary
/// is, and the release it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptStol {
    /// Where the binary is kept.
    pub path: PathBuf,
    /// The release, as the pin names it.
    pub version: String,
}

impl KeptStol {
    /// The `stol` of this tree's pin under the data folder `data`, found as
    /// the supervisor and the scripts find it ([`crate::stol::built`]).
    /// None when the pin does not read.
    #[must_use]
    pub fn of(data: &Path) -> Option<KeptStol> {
        crate::stol::built(data).ok().map(|built| KeptStol {
            version: built.pin.id().to_owned(),
            path: built.path,
        })
    }
}

/// What the program found of a proposed weave's file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StolSaid {
    /// `stol check` passed, with the release that checked it.
    Passed {
        /// The release, as the pin names it.
        version: String,
    },
    /// `stol check` failed, or could not run: its own words.
    Failed {
        /// What it wrote, or why it did not run.
        words: String,
    },
    /// No `stol` is kept on this device, so nothing checked the weave.
    NotKept,
}

/// Runs `stol check FILE` with `kept`, when its binary is there, on `file`
/// taken from the working folder `folder`. A file whose real place is not
/// inside the folder is not handed to `stol`. The process gets a clean
/// environment and [`CHECK_LIMIT`]. It blocks until `stol` ends.
#[must_use]
pub fn check(kept: Option<&KeptStol>, folder: &Path, file: &Path) -> StolSaid {
    let Some(kept) = kept.filter(|kept| kept.path.is_file()) else {
        return StolSaid::NotKept;
    };
    let failed = |words: String| StolSaid::Failed { words };
    let inside = match (folder.canonicalize(), file.canonicalize()) {
        (Ok(folder), Ok(file)) => file.starts_with(folder).then_some(file),
        (_, Err(err)) => return failed(format!("the weave's file cannot be read: {err}")),
        (Err(err), _) => return failed(format!("the working folder cannot be read: {err}")),
    };
    let Some(file) = inside else {
        return failed(String::from(
            "the weave's file is outside the working folder",
        ));
    };
    let mut command = Command::new(&kept.path);
    command
        .arg("check")
        .arg(&file)
        .current_dir(folder)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in KEPT.iter().chain(SYSTEM.iter()) {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let mut stol = match Tree::start(command) {
        Ok(stol) => stol,
        Err(err) => return failed(format!("stol did not start: {err}")),
    };
    let out = drain(stol.take_output());
    let err = drain(stol.take_errors());
    let mut notes = Vec::new();
    let (code, stopped) = wait(&mut stol, CHECK_LIMIT, &mut notes);
    let said = |pipe: std::thread::JoinHandle<crate::runner::Drained>| {
        pipe.join().map(|(bytes, _)| bytes).unwrap_or_default()
    };
    let (out, err) = (said(out), said(err));
    if code == Some(0) {
        return StolSaid::Passed {
            version: kept.version.clone(),
        };
    }
    let mut words = tail(if err.is_empty() { &out } else { &err })
        .trim()
        .to_owned();
    if stopped {
        words = format!(
            "stol check did not end within {} seconds",
            CHECK_LIMIT.as_secs()
        );
    } else if words.is_empty() {
        words = String::from("stol check failed and said nothing");
    }
    failed(words)
}
