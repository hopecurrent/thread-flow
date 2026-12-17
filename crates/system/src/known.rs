// SPDX-License-Identifier: LicenseRef-Proprietary
//! A process known again by its id, after a restart (`design/seams/system.md`,
//! "A process known again"). What the system says of a process comes from the
//! `sysinfo` crate's table of processes; ending one is each system file's
//! own.

use std::ffi::OsString;
use std::io;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::this;

/// What the system says of one process that runs now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    id: u32,
    started: Option<u64>,
    command_line: Vec<OsString>,
}

/// The process of id `id`, or none when no process of that id runs, or the
/// system does not say. A process runs from its start until it ends: one
/// that has ended is not known, though the system keeps it for a while,
/// for its parent to ask how it ended or for whatever still holds it open.
/// That is decided once, by the system's file (`ended`), and is what the
/// server's look at what an earlier run left reads (`WEAVE-left`), and what
/// [`Known::end`] holds to before it ends anything
/// (`design/seams/system.md`, "A process that has ended").
#[must_use]
pub fn known(id: u32) -> Option<Known> {
    let pid = Pid::from_u32(id);
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    let process = system.process(pid)?;
    if this::ended(id, process) {
        return None;
    }
    Some(Known {
        id,
        started: start_time(process.start_time()),
        command_line: process.cmd().to_vec(),
    })
}

/// A start time as the process table gives it: 0 is what it gives when it
/// could not read the process, and is no time.
pub(crate) fn start_time(seconds: u64) -> Option<u64> {
    (seconds != 0).then_some(seconds)
}

impl Known {
    /// The process's id.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// When the process started, in whole seconds since the Unix epoch, as
    /// the system says: two looks at one process read the same time, and a
    /// process given the same id later reads another. None when the system
    /// does not say, as for a process this account may not read: such a
    /// process cannot be told from another of its id.
    #[must_use]
    pub fn started(&self) -> Option<u64> {
        self.started
    }

    /// The process's command line, the program first.
    #[must_use]
    pub fn command_line(&self) -> &[OsString] {
        &self.command_line
    }

    /// Ends the process at once, with what it started, when it is still the
    /// one this says: the system is asked again first, and a process of
    /// this id that started at another time, or whose start the system does
    /// not say, is not touched. It must have been started as a
    /// [`crate::Tree`] by a run that has ended. Nothing is waited for.
    ///
    /// What it started is found as [`crate::Tree::end`] finds it
    /// (`design/seams/system.md`, "Known differences"): on Unix its process
    /// group is killed, then the process itself; on Windows the job it and
    /// all it started are in is opened again by a name made of its id and
    /// its start, and ended, a process whose parent has ended among them.
    ///
    /// # Errors
    ///
    /// `NotFound` when the process is no longer the one this says, or the
    /// system does not say when it started, or, on Windows, when it runs in
    /// no job of its name, and was ended alone; else the system's words
    /// when it refused.
    pub fn end(&self) -> io::Result<()> {
        let Some(started) = self.started else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the system did not say when this process started, so it cannot be told from \
                 another of its id",
            ));
        };
        this::end_known(self.id, started)
    }
}

/// The error for a process that is no longer the one that was known.
pub(crate) fn not_the_one() -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        "no process of this id that started at the known time runs",
    )
}
