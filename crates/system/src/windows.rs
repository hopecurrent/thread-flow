// SPDX-License-Identifier: LicenseRef-Proprietary
//! Windows: each thing the part offers, as Windows does it
//! (`design/seams/system.md`). The Unix file has the same functions with the
//! same signatures. The workspace forbids `unsafe`, so every call into
//! Windows itself is a library's.

use std::ffi::OsString;
use std::fs::File;
use std::future::Future;
use std::io;
use std::path::Path;
use std::process::Command;

use process_wrap::std::{CommandWrap, JobObject};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

// A tree of processes ---------------------------------------------------

/// The command as a tree: the program is put in a job object of its own,
/// which every process it starts joins, so ending the job ends them all.
pub(crate) fn tree_command(command: Command) -> CommandWrap {
    let mut wrap = CommandWrap::from(command);
    wrap.wrap(JobObject);
    wrap
}

// A process known again ------------------------------------------------

/// Ends the process `id` and every process it started. The job that held
/// them went with the run that made it, so they are found by the parent
/// each names; a process counts only when it started no earlier than its
/// parent, since Windows does not take a parent's id back from a child
/// whose parent ended, and may give that id to another process.
pub(crate) fn end_known(id: u32) -> io::Result<()> {
    let mut system = System::new().map_err(io::Error::other)?;
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let root = Pid::from_u32(id);
    let Some(leader) = system.process(root) else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no process of this id runs",
        ));
    };
    let mut tree = vec![(root, leader.start_time())];
    let mut next = 0;
    while let Some(&(parent, born)) = tree.get(next) {
        next += 1;
        let children: Vec<_> = system
            .processes()
            .iter()
            .filter(|(pid, process)| {
                process.parent() == Some(parent)
                    && process.start_time() >= born
                    && !tree.iter().any(|(known, _)| known == *pid)
            })
            .map(|(pid, process)| (*pid, process.start_time()))
            .collect();
        tree.extend(children);
    }
    let not_ended = tree
        .iter()
        .filter(|(pid, _)| system.process(*pid).is_some_and(|process| !process.kill()))
        .count();
    if not_ended == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the system did not end {not_ended} of its {} processes",
            tree.len()
        )))
    }
}

// Asked to stop --------------------------------------------------------

/// Listens for Ctrl-C and Ctrl-Break, and for the console closing, the
/// person logging off, and the system shutting down (`WEAVE-stop-signal`).
/// After the last three Windows ends the program by itself a few seconds
/// later, whatever it is doing.
pub(crate) fn asked_to_stop() -> io::Result<impl Future<Output = ()> + Send + 'static> {
    use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close, ctrl_logoff, ctrl_shutdown};
    let mut interrupt = ctrl_c()?;
    let mut broken = ctrl_break()?;
    let mut closed = ctrl_close()?;
    let mut logged_off = ctrl_logoff()?;
    let mut shut_down = ctrl_shutdown()?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = broken.recv() => {}
            _ = closed.recv() => {}
            _ = logged_off.recv() => {}
            _ = shut_down.recv() => {}
        }
    })
}

// A file only this account reads ---------------------------------------

/// A new file whose access list is protected and has one entry: full
/// control for this account. The `clack-private-fs` crate makes it so as it
/// creates the file, and reads it back before the file is handed out.
pub(crate) fn make_private_file(path: &Path) -> io::Result<File> {
    clack_private_fs::create_new_file(path)
}

/// The folders that are missing made with a protected access list of one
/// inheritable entry, full control for this account, so what is made in
/// them later is the same. A folder that was there already is only read:
/// Windows' access list cannot be narrowed here, so one open to others is
/// refused, with what the person types to close it.
pub(crate) fn make_private_folder(path: &Path) -> io::Result<()> {
    clack_private_fs::create_dir_all(path)?;
    match clack_private_fs::require_private_directory(path) {
        Ok(_guard) => Ok(()),
        Err(err) if refused(&err) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "other accounts on this device can open {}; run: {}",
                path.display(),
                icacls(path, "(OI)(CI)F")
            ),
        )),
        Err(err) => Err(err),
    }
}

/// Whether the file's access list grants this account alone, with full
/// control, and nothing to anyone else.
pub(crate) fn is_private(path: &Path) -> io::Result<bool> {
    match clack_private_fs::require_private_file(path) {
        Ok(()) => Ok(true),
        Err(err) if refused(&err) => Ok(false),
        Err(err) => Err(err),
    }
}

/// `icacls` and the file: the inherited entries taken away, and full control
/// given to this account alone.
pub(crate) fn how_to_make_private(path: &Path) -> String {
    icacls(path, "F")
}

/// Whether `err` is `clack-private-fs` refusing a file or folder that is not
/// private, and not the device failing to say.
fn refused(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::PermissionDenied && err.raw_os_error().is_none()
}

/// The `icacls` line that leaves `path` to this account alone, with `rights`.
fn icacls(path: &Path, rights: &str) -> String {
    let account = std::env::var("USERNAME").unwrap_or_else(|_| String::from("%USERNAME%"));
    format!(
        "icacls \"{}\" /inheritance:r /grant:r \"{account}:{rights}\"",
        path.display()
    )
}

// A program on the PATH ------------------------------------------------

/// The endings Windows runs when a program is named without one, from
/// `PATHEXT`, as its own shell does.
const ENDINGS: &str = ".COM;.EXE;.BAT;.CMD";

/// A name that has an ending is the file's whole name. Any other is tried
/// with each ending Windows runs, in the order `PATHEXT` gives them.
pub(crate) fn program_names(name: &str) -> Vec<OsString> {
    if Path::new(name).extension().is_some() {
        return vec![OsString::from(name)];
    }
    let endings = std::env::var("PATHEXT").unwrap_or_else(|_| String::from(ENDINGS));
    endings
        .split(';')
        .filter(|ending| !ending.is_empty())
        .map(|ending| OsString::from(format!("{name}{ending}")))
        .collect()
}
