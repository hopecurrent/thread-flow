// SPDX-License-Identifier: LicenseRef-Proprietary
//! The note the supervisor keeps of each `stol` process it starts, so that
//! a later start of the same data folder can stop one an earlier run left
//! behind (`WEAVE-left`, `specs/11-weaves.md`; `design/seams/weaves.md`,
//! "Running a weave").
//!
//! Thread Flow is an app on a person's device: it is force-quit, and it
//! crashes. A process it started then goes on, holding its port. The note
//! is `DATA/weaves/ID/process.json`: the process's id, which is also its
//! group's, and when the system says it started. A process is the one the
//! note names only when all of these hold ([`is_own`]):
//!
//! - a process of that id runs now;
//! - the system says it started at the time the note holds;
//! - its command line ends with `--host` and this weave's threading, a
//!   path under this data folder.
//!
//! Nothing here looks a process up by its name, and nothing is stopped on
//! the id alone: an id the system gave to another process since fails the
//! second or the third, and is left alone.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::threading;

/// The note's file name, beside the weave's threading.
pub const FILE: &str = "process.json";

/// What is noted of one started process.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    /// The process's id. It leads a process group of its own, so this is
    /// the group's id too.
    pub pid: u32,
    /// When the process started, in the system's own words.
    pub started: String,
}

/// Where the note of the weave whose threading is `threading` is kept.
#[must_use]
pub fn path(threading: &Path) -> PathBuf {
    threading.with_file_name(FILE)
}

/// One column of what the system says of the process `pid`, or none when
/// no such process is there. The words do not depend on the person's
/// language or time zone, so two runs read the same start time.
#[cfg(unix)]
fn ps(pid: u32, column: &str) -> Option<String> {
    let said = std::process::Command::new("/bin/ps")
        .args(["-ww", "-p", &pid.to_string(), "-o", column])
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&said.stdout).trim().to_owned();
    (said.status.success() && !text.is_empty()).then_some(text)
}

/// Where there is no `ps`, nothing is known of a process, so none is ever
/// taken for the supervisor's own.
#[cfg(not(unix))]
fn ps(_pid: u32, _column: &str) -> Option<String> {
    None
}

/// Whether a process of this id runs now. One that has ended and waits
/// only for its parent to ask holds nothing, and does not run.
#[must_use]
pub fn runs(pid: u32) -> bool {
    ps(pid, "stat=").is_some_and(|state| !state.starts_with('Z'))
}

/// When the system says the process `pid` started, or none when no such
/// process is there.
#[must_use]
pub fn started(pid: u32) -> Option<String> {
    ps(pid, "lstart=")
}

/// Whether the process `note` names is still the one that was noted, the
/// `stol` started from `threading`: it runs, it started when the note
/// says, and its command line ends with `--host` and that threading.
#[must_use]
pub fn is_own(note: &Note, threading: &Path) -> bool {
    let host = format!(" --host {}", threading.display());
    runs(note.pid)
        && started(note.pid).as_deref() == Some(note.started.as_str())
        && ps(note.pid, "command=").is_some_and(|command| command.ends_with(&host))
}

/// Notes the process `pid`, just started from `threading`. The note is
/// written whole or not at all.
///
/// # Errors
///
/// When the system does not say when the process started, or the note
/// cannot be written.
pub fn write(threading: &Path, pid: u32) -> io::Result<()> {
    let started = started(pid)
        .ok_or_else(|| io::Error::other("the system did not say when the process started"))?;
    let text = serde_json::to_vec(&Note { pid, started }).map_err(io::Error::other)?;
    let file = path(threading);
    let draft = file.with_extension("json.new");
    fs::write(&draft, text)?;
    fs::rename(&draft, &file)
}

/// Removes the note beside `threading`. A note that is not there is no
/// failure, and one that cannot be removed is only tried again: at the next
/// start its process is found gone, or not its own, and the note goes then.
pub fn remove(threading: &Path) {
    drop(fs::remove_file(path(threading)));
}

/// Every note under the data folder `data`: the weave's id, which is the
/// name of its folder, and what the note holds, or none for a note that
/// cannot be read. In the order of the ids.
#[must_use]
pub fn notes(data: &Path) -> Vec<(String, Option<Note>)> {
    let Ok(folders) = fs::read_dir(data.join(threading::FOLDER)) else {
        return Vec::new();
    };
    let mut notes: Vec<(String, Option<Note>)> = folders
        .filter_map(Result::ok)
        .filter_map(|folder| {
            let id = folder.file_name().into_string().ok()?;
            let text = fs::read(folder.path().join(FILE)).ok()?;
            Some((id, serde_json::from_slice(&text).ok()))
        })
        .collect();
    notes.sort_by(|one, other| one.0.cmp(&other.0));
    notes
}
