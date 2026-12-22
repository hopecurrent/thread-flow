// SPDX-License-Identifier: LicenseRef-Proprietary
//! Unix: each thing the part offers, as Unix does it
//! (`design/seams/system.md`). The Windows file has the same functions with
//! the same signatures.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::OnceLock;

use nix::sys::signal::{Signal, kill, killpg};
use nix::unistd::{Pid, SysconfVar, sysconf};
use process_wrap::std::{ChildWrapper, CommandWrap, ProcessGroup};
use tokio::signal::unix::{SignalKind, signal};

use crate::known::{known, not_the_one};
use crate::private::NotPrivate;
use crate::stop::Heard;

// A tree of processes ---------------------------------------------------

/// The command as a tree: the program leads a process group of its own, so
/// ending the group ends what it started. A process group is apart from
/// the terminal's, so the interrupt typed there does not reach it.
pub(crate) fn tree_command(command: Command) -> CommandWrap {
    let mut wrap = CommandWrap::from(command);
    wrap.wrap(ProcessGroup::leader());
    wrap
}

/// Kills the tree's process group, then the program itself, which a
/// program that moved to another group would escape otherwise. A kill
/// either way that the system refused is the error; the program's own is
/// said first.
pub(crate) fn end_tree(child: &mut dyn ChildWrapper) -> io::Result<()> {
    let group = child.start_kill();
    let program = child.inner_mut().start_kill();
    program.and(group)
}

/// The process id `id` as Unix takes it.
fn pid(id: u32) -> io::Result<Pid> {
    i32::try_from(id)
        .map(Pid::from_raw)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "no process has this id"))
}

// A process known again ------------------------------------------------

/// A process the table lists has ended when it is a zombie: it has ended,
/// and waits only for its parent to ask how.
pub(crate) fn ended(_id: u32, listed: &sysinfo::Process) -> bool {
    listed.status() == sysinfo::ProcessStatus::Zombie
}

/// When the process `id` started, in whole seconds since the Unix epoch. A
/// Mac keeps that time itself. Linux keeps the time since the boot, and
/// the table adds the boot's time on the wall clock (`btime`), which Linux
/// works out again at each look and which moves when the clock is set: two
/// looks at one process could then read starts a second or more apart, and
/// a process would not be known again as the one a note names. So on Linux
/// the boot's time is read once, at this program's first look, and every
/// later look counts from it.
pub(crate) fn started(id: u32, listed: &sysinfo::Process) -> Option<u64> {
    if !cfg!(target_os = "linux") {
        return crate::known::start_time(listed.start_time());
    }
    static BOOT: OnceLock<Option<u64>> = OnceLock::new();
    let boot = (*BOOT.get_or_init(|| {
        let stat = fs::read_to_string("/proc/stat").ok()?;
        stat.lines()
            .find_map(|line| line.strip_prefix("btime "))
            .and_then(|seconds| seconds.trim().parse().ok())
    }))?;
    let ticks = u64::try_from(sysconf(SysconfVar::CLK_TCK).ok()??).ok()?;
    let stat = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
    since_boot(&stat, ticks)
        .and_then(|seconds| boot.checked_add(seconds))
        .and_then(crate::known::start_time)
}

/// The whole seconds from the boot to a process's start, from its line in
/// `/proc/ID/stat`, read as `proc_pid_stat(5)` says: the start is the 22nd
/// field, in `ticks` a second, and the second field, the program's name in
/// brackets, may hold spaces and brackets itself, so the fields are counted
/// after its last closing bracket.
pub(crate) fn since_boot(stat: &str, ticks: u64) -> Option<u64> {
    let (_, after) = stat.rsplit_once(')')?;
    let start: u64 = after.split_whitespace().nth(19)?.parse().ok()?;
    start.checked_div(ticks)
}

/// Ends the process `id` that started at `started`, with all it started:
/// it led a process group of its own, whose id is its own, and the group
/// is killed, then the process itself, as [`end_tree`] does. The process is
/// known again just before, so nothing is killed in the name of an id the
/// system gave to another; between that look and the kill no handle holds
/// the process, so the two are as close as Unix allows.
pub(crate) fn end_known(id: u32, started: u64) -> io::Result<()> {
    if known(id).and_then(|process| process.started()) != Some(started) {
        return Err(not_the_one());
    }
    let pid = pid(id)?;
    let group = killpg(pid, Signal::SIGKILL).map_err(io::Error::from);
    let process = kill(pid, Signal::SIGKILL).map_err(io::Error::from);
    process.and(group)
}

// Asked to stop --------------------------------------------------------

/// Listens for the interrupt, and for the signals a request to terminate, a
/// logout, and a closed terminal send: SIGTERM and SIGHUP.
#[derive(Debug)]
pub(crate) struct Requests {
    interrupt: tokio::signal::unix::Signal,
    terminate: tokio::signal::unix::Signal,
    hung_up: tokio::signal::unix::Signal,
}

impl Requests {
    pub(crate) fn listen() -> io::Result<Requests> {
        Ok(Requests {
            interrupt: signal(SignalKind::interrupt())?,
            terminate: signal(SignalKind::terminate())?,
            hung_up: signal(SignalKind::hangup())?,
        })
    }

    /// The next of the three; the listening has ended only when it has for
    /// all three.
    pub(crate) async fn next(&mut self) -> Heard {
        tokio::select! {
            Some(()) = self.interrupt.recv() => Heard::AskedToStop,
            Some(()) = self.terminate.recv() => Heard::AskedToStop,
            Some(()) = self.hung_up.recv() => Heard::AskedToStop,
            else => Heard::ListeningEnded,
        }
    }
}

// A file only this account reads ---------------------------------------

/// A new file of mode 0600.
pub(crate) fn make_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(0o600);
    options.open(path)
}

/// The folder and each missing one above it made with mode 0700 as they are
/// made, and the folder's own mode set to 0700, which narrows one that was
/// there.
pub(crate) fn make_private_folder(path: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// One new folder of mode 0700, made so.
pub(crate) fn make_new_private_folder(path: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(path)
}

/// Whether no bit of `mode` lets the group or others in.
fn closed_to_others(mode: u32) -> bool {
    mode & 0o077 == 0
}

/// The file opened, and the mode of the open file itself checked.
pub(crate) fn open_private_file(path: &Path) -> io::Result<File> {
    let file = File::open(path)?;
    if closed_to_others(file.metadata()?.permissions().mode()) {
        Ok(file)
    } else {
        Err(NotPrivate::new(
            format!("other accounts on this device can open {}", path.display()),
            Some(format!("chmod 600 '{}'", path.display())),
        )
        .into_error())
    }
}

/// Whether no bit of the file's mode lets the group or others in.
pub(crate) fn is_private(path: &Path) -> io::Result<bool> {
    Ok(closed_to_others(fs::metadata(path)?.permissions().mode()))
}

// A program on the PATH ------------------------------------------------

/// A program's file has the program's name.
pub(crate) fn program_names(name: &str) -> Vec<OsString> {
    vec![OsString::from(name)]
}

/// A name holds every mark but the separator of folders and the zero.
pub(crate) fn name_holds(mark: char) -> bool {
    mark != '/' && mark != '\0'
}

/// A program's file has the program's name.
pub(crate) fn program_file_name(name: &str) -> OsString {
    OsString::from(name)
}

// A path made real ------------------------------------------------------

/// A real path as Unix gives it is the one form a path has, and every
/// program reads it.
pub(crate) fn readable(real: PathBuf) -> PathBuf {
    real
}

// Where apps keep a person's data --------------------------------------

/// On a Mac `~/Library/Application Support`; on any other Unix
/// `$XDG_DATA_HOME`, or `~/.local/share`.
pub(crate) fn app_data_folder(
    set: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<PathBuf, &'static str> {
    let home = || set("HOME").ok_or("HOME");
    if cfg!(target_os = "macos") {
        return Ok(home()?.join("Library").join("Application Support"));
    }
    match set("XDG_DATA_HOME") {
        Some(base) => Ok(base),
        None => Ok(home()?.join(".local").join("share")),
    }
}

// A command made runnable ----------------------------------------------

/// A file whose name holds no dot is a command, and is given mode 0755, so
/// this account writes it and every account runs it; a file whose name holds
/// a dot is data, and its mode is left as it is.
pub(crate) fn mark_runnable(path: &Path) -> io::Result<()> {
    let command = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| !name.contains('.'));
    if command {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

// What a program started here needs of the environment -----------------

/// The search path, the home, the language, and the folder for temporary
/// files.
pub(crate) const KEPT: &[&str] = &["PATH", "HOME", "LANG", "TMPDIR"];

// A command that could not be launched --------------------------------

/// A status for a command that could not be launched: Unix reads a wait
/// status whose low byte is the signal and whose next byte is the exit
/// code, so `1 << 8` is a process that exited with code 1.
pub(crate) fn failed_status() -> ExitStatus {
    use std::os::unix::process::ExitStatusExt;
    ExitStatus::from_raw(1 << 8)
}

#[cfg(test)]
mod tests {
    use super::since_boot;

    /// The start is the 22nd field, counted after the name's last closing
    /// bracket, whatever the name holds, in whole seconds of `ticks`.
    #[test]
    fn a_start_is_read_after_the_name_in_whole_seconds() {
        let fields = "S 1 7 7 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 123456 0 0";
        let stat = format!("4321 (sh (a) b) {fields}");
        let plain = format!("4321 (sh) {fields}");
        assert_eq!(
            (
                since_boot(&stat, 100),
                since_boot(&plain, 100),
                since_boot(&stat, 0),
                since_boot("4321 sh", 100),
            ),
            (Some(1234), Some(1234), None, None)
        );
    }
}
