// SPDX-License-Identifier: LicenseRef-Proprietary
//! Windows: each thing the part offers, as Windows does it
//! (`design/seams/system.md`). The Unix file has the same functions with the
//! same signatures. The workspace forbids `unsafe`, so every call into
//! Windows is a library's, and one thing is done by a program Windows ships:
//! a process an earlier run left is ended by `taskkill.exe`, which the
//! `sysinfo` crate runs, since no library that passes the checks of
//! `design/seams/system.md`, "Dependencies", ends a process by its handle.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;

use process_wrap::std::{ChildWrapper, CommandWrap, CreationFlags, JobObject};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::signal::windows::{
    CtrlBreak, CtrlC, CtrlClose, CtrlLogoff, CtrlShutdown, ctrl_break, ctrl_c, ctrl_close,
    ctrl_logoff, ctrl_shutdown,
};

use crate::known::{not_the_one, start_time};
use crate::private::NotPrivate;
use crate::stop::Heard;

// A tree of processes ---------------------------------------------------

/// `CREATE_NO_WINDOW`: the program gets a console of its own that has no
/// window, so no window opens for it when this program has none, and Ctrl-C
/// and Ctrl-Break typed in this program's console do not reach it. It is
/// given through `process-wrap`'s `CreationFlags`, which its job object
/// keeps; a flag set on the command itself the job object would overwrite.
const NO_WINDOW: u32 = 0x0800_0000;

/// The command as a tree: the program is put in a job object of its own,
/// which every process it starts joins and none may leave, so ending the
/// job ends them all, the program itself among them. It has no window and
/// shares no console with this program ([`NO_WINDOW`]).
pub(crate) fn tree_command(command: Command) -> CommandWrap {
    let mut wrap = CommandWrap::from(command);
    wrap.wrap(CreationFlags(NO_WINDOW));
    wrap.wrap(JobObject);
    wrap
}

/// Ends the job, and with it the program and all it started: the job does
/// not let a process leave it, so the program cannot escape.
pub(crate) fn end_tree(child: &mut dyn ChildWrapper) -> io::Result<()> {
    child.start_kill()
}

// A process known again ------------------------------------------------

/// Ends the process `id` that started at `started`, and each process whose
/// chain of parents leads to it. The job that held them went with the run
/// that made it, so they are found in one look at the process table: a
/// process counts when its parent counts and it started no earlier than
/// that parent, since Windows keeps a parent's id in a child whose parent
/// ended and may give that id to another process; one whose start the
/// table does not say is not counted.
///
/// What escapes, and is said in `design/seams/system.md`: a process started
/// after the look; a process whose parent ended before the look, since
/// nothing then leads to it; and one whose start time the system does not
/// say. Each process is ended by `sysinfo`, which runs
/// `taskkill.exe /PID ID /F` for it, one after another, by its id alone.
pub(crate) fn end_known(id: u32, started: u64) -> io::Result<()> {
    let mut system = System::new().map_err(io::Error::other)?;
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let root = Pid::from_u32(id);
    if system
        .process(root)
        .and_then(|process| start_time(process.start_time()))
        != Some(started)
    {
        return Err(not_the_one());
    }
    let mut tree = vec![(root, started)];
    let mut next = 0;
    while let Some(&(parent, born)) = tree.get(next) {
        next += 1;
        let children: Vec<_> = system
            .processes()
            .iter()
            .filter_map(|(pid, process)| {
                let start = start_time(process.start_time())?;
                (process.parent() == Some(parent)
                    && start >= born
                    && !tree.iter().any(|(known, _)| known == pid))
                .then_some((*pid, start))
            })
            .collect();
        tree.extend(children);
    }
    let refused: Vec<Pid> = tree
        .iter()
        .filter(|(pid, _)| system.process(*pid).is_some_and(|process| !process.kill()))
        .map(|(pid, _)| *pid)
        .collect();
    // A kill refused because the process had already gone, as the console
    // of a process ended just before it goes, is no refusal: only a process
    // that still runs, as the same process, counts.
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&refused),
        true,
        ProcessRefreshKind::nothing(),
    );
    let not_ended = tree
        .iter()
        .filter(|(pid, start)| {
            refused.contains(pid)
                && system
                    .process(*pid)
                    .and_then(|process| start_time(process.start_time()))
                    == Some(*start)
        })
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

/// Listens for Ctrl-C and Ctrl-Break, the console closing, the person
/// logging off, and the system shutting down. Windows passes the last two
/// only to a program that has loaded no window library; after the last
/// three it ends the program by itself about five seconds later, whatever
/// the program is doing (`design/seams/system.md`, "Known differences").
#[derive(Debug)]
pub(crate) struct Requests {
    interrupt: CtrlC,
    broken: CtrlBreak,
    closed: CtrlClose,
    logged_off: CtrlLogoff,
    shut_down: CtrlShutdown,
}

impl Requests {
    pub(crate) fn listen() -> io::Result<Requests> {
        Ok(Requests {
            interrupt: ctrl_c()?,
            broken: ctrl_break()?,
            closed: ctrl_close()?,
            logged_off: ctrl_logoff()?,
            shut_down: ctrl_shutdown()?,
        })
    }

    /// The next of the five. tokio's listeners on Windows never end, so the
    /// listening ends only when all five have.
    pub(crate) async fn next(&mut self) -> Heard {
        tokio::select! {
            Some(()) = self.interrupt.recv() => Heard::AskedToStop,
            Some(()) = self.broken.recv() => Heard::AskedToStop,
            Some(()) = self.closed.recv() => Heard::AskedToStop,
            Some(()) = self.logged_off.recv() => Heard::AskedToStop,
            Some(()) = self.shut_down.recv() => Heard::AskedToStop,
            else => Heard::ListeningEnded,
        }
    }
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
/// `clack-private-fs` cannot narrow an access list, so one open to others
/// is refused with why, and the line that closes it.
pub(crate) fn make_private_folder(path: &Path) -> io::Result<()> {
    clack_private_fs::create_dir_all(path).map_err(|err| refusal(path, true, err))?;
    clack_private_fs::require_private_directory(path)
        .map(drop)
        .map_err(|err| refusal(path, true, err))
}

/// One new folder made with the protected access list of one inheritable
/// entry by `clack-private-fs`, which takes no folder that is there.
pub(crate) fn make_new_private_folder(path: &Path) -> io::Result<()> {
    clack_private_fs::create_dir(path).map_err(|err| refusal(path, true, err))
}

/// `FILE_SHARE_READ`: while the file is open here, others may read it but
/// not write, rename or delete it, so the file the path names is the one
/// opened until it is closed.
const SHARE_READ: u32 = 0x1;

/// The file opened first, so nothing can take its place; then the file at
/// its path checked, which while it is open is the one opened; then the
/// two compared by when they were made and their size, so a file that
/// came between the open and the check is refused.
pub(crate) fn open_private_file(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(path)?;
    clack_private_fs::require_private_file(path).map_err(|err| refusal(path, false, err))?;
    let (opened, named) = (file.metadata()?, std::fs::metadata(path)?);
    if (opened.creation_time(), opened.file_size()) == (named.creation_time(), named.file_size()) {
        Ok(file)
    } else {
        Err(io::Error::other(format!(
            "{} was put in place of another while it was opened",
            path.display()
        )))
    }
}

/// Whether the file's access list grants this account alone, with full
/// control, and nothing to anyone else.
pub(crate) fn is_private(path: &Path) -> io::Result<bool> {
    match clack_private_fs::require_private_file(path).map_err(|err| refusal(path, false, err)) {
        Ok(()) => Ok(true),
        Err(err) if NotPrivate::of(&err).is_some() => Ok(false),
        Err(err) => Err(err),
    }
}

/// `err` from `clack-private-fs` about `path`, a folder when `folder`: a
/// refusal of a file or folder that is not private, which carries no error
/// of the system's own, as a [`NotPrivate`] that says why in plain words;
/// any other error as it is. The library's reasons are told apart by its
/// words, which are fixed in its release.
fn refusal(path: &Path, folder: bool, err: io::Error) -> io::Error {
    if err.kind() != io::ErrorKind::PermissionDenied || err.raw_os_error().is_some() {
        return err;
    }
    let shown = shown(path);
    let shown = shown.display();
    let said = err.to_string();
    let list = || Some(icacls(path, if folder { "(OI)(CI)F" } else { "F" }));
    let (reason, fix) = if said.contains("reparse point") {
        (
            format!(
                "{shown} is reached through a link or a junction, or is not a plain {}, so it \
                 cannot be shown to be this account's alone; give it a path with no link in it",
                if folder { "folder" } else { "file" }
            ),
            None,
        )
    } else if said.contains("default file owner") {
        (
            String::from(
                "this account makes its new files owned by another account, so no file it makes \
                 can be shown to be its own",
            ),
            None,
        )
    } else if said.contains("not owned exclusively") {
        (
            format!(
                "other accounts on this device may open {shown}: its access list has entries \
                 for others, which the icacls line mends, or another account owns it"
            ),
            list(),
        )
    } else if said.contains("DACL") {
        (
            format!(
                "other accounts on this device can open {shown}: its access list has entries \
                 for others, or takes them from the folder above it{}",
                if folder {
                    ", and on Windows a folder that is there is not narrowed for you"
                } else {
                    ""
                }
            ),
            list(),
        )
    } else {
        (
            format!("{shown} cannot be shown to be this account's alone: {said}"),
            None,
        )
    };
    NotPrivate::new(reason, fix).into_error()
}

/// `path` as a person writes it: a drive's path in Windows' verbatim form,
/// as the standard library's `canonicalize` gives it, without that form's
/// start, which a person never types; any other path as it is.
fn shown(path: &Path) -> PathBuf {
    let mut parts = path.components();
    match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(drive) => {
                let mut plain = PathBuf::from(format!("{}:", char::from(drive)));
                plain.extend(parts);
                plain
            }
            _ => path.to_path_buf(),
        },
        _ => path.to_path_buf(),
    }
}

/// The `icacls` line that leaves `path` to this account alone, with
/// `rights`: the entries it takes from above taken away, and full control
/// given to this account, named with its domain, so a local account of the
/// same name is never meant.
fn icacls(path: &Path, rights: &str) -> String {
    let named = |name: &str| std::env::var(name).unwrap_or_else(|_| format!("%{name}%"));
    format!(
        "icacls \"{}\" /inheritance:r /grant:r \"{}\\{}:{rights}\"",
        shown(path).display(),
        named("USERDOMAIN"),
        named("USERNAME")
    )
}

// A program on the PATH ------------------------------------------------

/// The endings Windows starts as a program, in the order its own shell
/// tries them when `PATHEXT` names none of them.
const RUNNABLE: [&str; 4] = [".COM", ".EXE", ".BAT", ".CMD"];

/// Whether `ending` is one Windows starts as a program.
fn runnable(ending: &str) -> bool {
    RUNNABLE
        .iter()
        .any(|runs| runs.eq_ignore_ascii_case(ending))
}

/// A name that ends as a program Windows starts is the file's whole name.
/// Any other is tried with each ending `PATHEXT` names that Windows starts
/// as a program, in its order; a `PATHEXT` that is not set, is empty, or
/// names none of them counts as `.COM;.EXE;.BAT;.CMD`. An ending such as
/// `.JS` or `.VBS`, which `PATHEXT` often names, is never chosen: Windows
/// opens such a file with another program, and does not start it.
pub(crate) fn program_names(name: &str) -> Vec<OsString> {
    let ends_runnable = Path::new(name)
        .extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| runnable(&format!(".{ending}")));
    if ends_runnable {
        return vec![OsString::from(name)];
    }
    let listed = std::env::var("PATHEXT").unwrap_or_default();
    let mut endings: Vec<&str> = listed
        .split(';')
        .filter(|ending| runnable(ending))
        .collect();
    if endings.is_empty() {
        endings = RUNNABLE.to_vec();
    }
    endings
        .into_iter()
        .map(|ending| OsString::from(format!("{name}{ending}")))
        .collect()
}

/// A program's file ends in `.exe`.
pub(crate) fn program_file_name(name: &str) -> OsString {
    OsString::from(format!("{name}.exe"))
}

// Where apps keep a person's data --------------------------------------

/// `%APPDATA%`, the person's roaming folder of apps' data.
pub(crate) fn app_data_folder(
    set: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<PathBuf, &'static str> {
    set("APPDATA").ok_or("APPDATA")
}
