// SPDX-License-Identifier: LicenseRef-Proprietary
//! A process known again by its id, after a restart (`design/seams/system.md`,
//! "A process known again"). What the system says of a process comes from the
//! `sysinfo` crate's table of processes; ending one is the system's own.

use std::ffi::OsString;
use std::io;

use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind};

use crate::this;

/// What the system says of one process that runs now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    id: u32,
    started: u64,
    command_line: Vec<OsString>,
}

/// The process of id `id`, or none when no process of that id runs, or the
/// system does not say. One that has ended and waits only for its parent to
/// ask holds nothing, and does not run.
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
    if process.status() == ProcessStatus::Zombie {
        return None;
    }
    Some(Known {
        id,
        started: process.start_time(),
        command_line: process.cmd().to_vec(),
    })
}

impl Known {
    /// The process's id.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// When the process started, in whole seconds since the Unix epoch, as
    /// the system says: two looks at one process read the same time, and a
    /// process given the same id later reads another.
    #[must_use]
    pub fn started(&self) -> u64 {
        self.started
    }

    /// The process's command line, the program first.
    #[must_use]
    pub fn command_line(&self) -> &[OsString] {
        &self.command_line
    }

    /// Asks the process to stop cleanly, and does not wait for it.
    ///
    /// # Errors
    ///
    /// The system's words when it refused.
    pub fn ask_to_stop(&self) -> io::Result<()> {
        this::ask_to_stop(self.id)
    }

    /// Ends the process at once with every process it started, as
    /// [`crate::Tree::end`] does: it must have been started as a
    /// [`crate::Tree`]. Nothing is waited for. The caller knows it again
    /// first ([`known`]), so nothing is ended in the name of an id the system
    /// has given to another process since.
    ///
    /// # Errors
    ///
    /// The system's words when it refused.
    pub fn end(&self) -> io::Result<()> {
        this::end_known(self.id)
    }
}
