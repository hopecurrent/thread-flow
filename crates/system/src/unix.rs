// SPDX-License-Identifier: LicenseRef-Proprietary
//! Unix: each thing the part offers, as Unix does it
//! (`design/seams/system.md`). The Windows file has the same functions with
//! the same signatures.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::io;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::Path;
use std::process::Command;

use nix::sys::signal::{Signal, kill, killpg};
use nix::unistd::Pid;
use process_wrap::std::{CommandWrap, ProcessGroup};

// A tree of processes ---------------------------------------------------

/// The command as a tree: the program leads a process group of its own, so
/// ending the group ends what it started.
pub(crate) fn tree_command(command: Command) -> CommandWrap {
    let mut wrap = CommandWrap::from(command);
    wrap.wrap(ProcessGroup::leader());
    wrap
}

/// The process id `id` as Unix takes it.
fn pid(id: u32) -> io::Result<Pid> {
    i32::try_from(id)
        .map(Pid::from_raw)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "no process has this id"))
}

/// Asks the process `id` to stop cleanly: SIGTERM, to it alone.
pub(crate) fn ask_to_stop(id: u32) -> io::Result<()> {
    kill(pid(id)?, Signal::SIGTERM).map_err(io::Error::from)
}

// A process known again ------------------------------------------------

/// Ends the process `id` with all it started: it leads a process group of
/// its own, whose id is its own, and the group is killed.
pub(crate) fn end_known(id: u32) -> io::Result<()> {
    killpg(pid(id)?, Signal::SIGKILL).map_err(io::Error::from)
}

// Asked to stop --------------------------------------------------------

/// Listens for the interrupt, and for the signals a quit, a logout, and a
/// closed terminal send: SIGTERM and SIGHUP (`WEAVE-stop-signal`).
pub(crate) fn asked_to_stop() -> io::Result<impl Future<Output = ()> + Send + 'static> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut quit = signal(SignalKind::terminate())?;
    let mut hung_up = signal(SignalKind::hangup())?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = quit.recv() => {}
            _ = hung_up.recv() => {}
        }
    })
}

// A file only this account reads ---------------------------------------

/// A new file of mode 0600.
pub(crate) fn make_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(0o600);
    options.open(path)
}

/// The folder and those above it made, and the folder's mode set to 0700.
pub(crate) fn make_private_folder(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// Whether no bit of the mode lets the group or others in.
pub(crate) fn is_private(path: &Path) -> io::Result<bool> {
    Ok(fs::metadata(path)?.permissions().mode() & 0o077 == 0)
}

/// `chmod 600` and the file.
pub(crate) fn how_to_make_private(path: &Path) -> String {
    format!("chmod 600 '{}'", path.display())
}

// A program on the PATH ------------------------------------------------

/// A program's file has the program's name.
pub(crate) fn program_names(name: &str) -> Vec<OsString> {
    vec![OsString::from(name)]
}
