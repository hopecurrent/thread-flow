// SPDX-License-Identifier: LicenseRef-Proprietary
//! The note the supervisor keeps of each `stol` process it starts, so that
//! a later start of the same data folder can stop one an earlier run left
//! behind (`WEAVE-left`, `specs/11-weaves.md`; `design/seams/weaves.md`,
//! "Running a weave").
//!
//! Thread Flow is an app on a person's device: it is force-quit, and it
//! crashes. A process it started then goes on, holding its port. The note
//! is `DATA/weaves/ID/process.json`: the process's id, by which the system
//! knows it and all it started again ([`thread_flow_system::known`]), and
//! when the system says it started. A process is the one the note names only
//! when all of these hold ([`own`]):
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

use thread_flow_system::{Known, known};

use crate::threading;

/// The note's file name, beside the weave's threading.
pub const FILE: &str = "process.json";

/// What is noted of one started process.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    /// The process's id. It was started as a tree
    /// ([`thread_flow_system::Tree`]), so this id names all it started too.
    pub pid: u32,
    /// When the process started, as the system says: whole seconds since
    /// the Unix epoch, in decimal. A note an earlier build wrote holds the
    /// time as `ps -o lstart` said it in UTC, such as
    /// `Thu Dec 17 21:33:33 2026`, and is still read ([`own`]).
    pub started: String,
}

/// Where the note of the weave whose threading is `threading` is kept.
#[must_use]
pub fn path(threading: &Path) -> PathBuf {
    threading.with_file_name(FILE)
}

/// Whether a process of this id runs now. One that has ended and waits
/// only for its parent to ask holds nothing, and does not run.
#[must_use]
pub fn runs(pid: u32) -> bool {
    known(pid).is_some()
}

/// When the system says the process `pid` started, or none when no such
/// process is there or the system does not say. Two looks at one process
/// read the same words.
#[must_use]
pub fn started(pid: u32) -> Option<String> {
    known(pid)
        .and_then(|process| process.started())
        .map(|seconds| seconds.to_string())
}

/// The seconds since the Unix epoch a note's start time allows, first and
/// last. A note of this build holds one second. A note of an earlier build
/// holds `ps -o lstart` in UTC, `Www Mmm dd hh:mm:ss yyyy`, which `ps` and
/// the process table may round a second apart, so it allows the second
/// after too. None for words of neither form.
fn noted_seconds(started: &str) -> Option<(u64, u64)> {
    if let Ok(seconds) = started.parse::<u64>() {
        return Some((seconds, seconds));
    }
    let [_weekday, month, day, time, year] = started
        .split_whitespace()
        .collect::<Vec<_>>()
        .try_into()
        .ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|name| *name == month)?;
    let [hours, minutes, seconds] = time
        .split(':')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()?;
    let days = days_since_epoch(year.parse().ok()?, month, day.parse().ok()?)?;
    let at = days * 86_400 + hours * 3_600 + minutes * 60 + seconds;
    Some((at, at + 1))
}

/// The days from 1970-01-01 to the day `day` of the month `month`, counted
/// from 0 for January, of the year `year`, by the Gregorian calendar.
fn days_since_epoch(year: u64, month: usize, day: u64) -> Option<u64> {
    const BEFORE: [u64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    if year < 1970 || !(1..=31).contains(&day) {
        return None;
    }
    let years: u64 = (1970..year)
        .map(|one| if leap(one) { 366 } else { 365 })
        .sum();
    let leap_day = u64::from(month > 1 && leap(year));
    Some(years + BEFORE.get(month)? + leap_day + day - 1)
}

/// The process `note` names, when it is still the one that was noted, the
/// `stol` started from `threading`: it runs, it started when the note says,
/// and its command line ends with `--host` and that threading. None when
/// any of them fails, or the system does not say when it started.
#[must_use]
pub fn own(note: &Note, threading: &Path) -> Option<Known> {
    let (first, last) = noted_seconds(&note.started)?;
    known(note.pid).filter(|process| {
        process
            .started()
            .is_some_and(|seconds| (first..=last).contains(&seconds))
            && matches!(
                process.command_line(),
                [.., host, path] if host == "--host" && Path::new(path) == threading
            )
    })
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
