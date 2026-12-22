// SPDX-License-Identifier: LicenseRef-Proprietary
//! Windows: each thing the part offers, as Windows does it
//! (`design/seams/system.md`). The Unix file has the same functions with the
//! same signatures. Windows' own interfaces are called through Microsoft's
//! bindings, `windows-sys`, with no other crate between
//! (`design/decisions/0026-the-windows-file-calls-windows-itself.md`). Every
//! such call is `unsafe` in Rust, and all of them are in one module,
//! `calls`, the one place of the workspace where `unsafe` is allowed; this
//! file and `access` are safe Rust.

#[allow(
    unsafe_code,
    reason = "the one exception to the workspace's rule: \
              design/decisions/0026-the-windows-file-calls-windows-itself.md"
)]
#[path = "windows/calls.rs"]
mod calls;

#[path = "windows/access.rs"]
mod access;

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::BorrowedHandle;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::{Command, ExitStatus};

use process_wrap::std::{ChildWrapper, CommandWrap, CommandWrapper, CreationFlags, resume_process};
use tokio::signal::windows::{
    CtrlBreak, CtrlC, CtrlClose, CtrlLogoff, CtrlShutdown, ctrl_break, ctrl_c, ctrl_close,
    ctrl_logoff, ctrl_shutdown,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, READ_CONTROL,
    WRITE_DAC, WRITE_OWNER,
};

use crate::known::{not_the_one, start_time};
use crate::private::{Cause, NotPrivate};
use crate::stop::Heard;
use access::{Descriptor, Fault, Kind, Sid};
use calls::Process;

// A tree of processes ---------------------------------------------------

/// `CREATE_NO_WINDOW`: the program gets a console of its own that has no
/// window, so no window opens for it when this program has none, and Ctrl-C
/// and Ctrl-Break typed in this program's console do not reach it.
const NO_WINDOW: u32 = 0x0800_0000;

/// `CREATE_SUSPENDED`: the program is made and does not run until it is put
/// in its job ([`InAJob`]), so nothing it starts is ever outside the job.
const SUSPENDED: u32 = 0x0000_0004;

/// The name of the job of the tree whose program has the id `id` and
/// started at `started`, in whole seconds since the Unix epoch: what the
/// note of a process left behind holds (`WEAVE-left`), so a later run finds
/// the job again by it. It is in this session's own space of names.
fn job_name(id: u32, started: u64) -> String {
    format!(r"Local\thread-flow-tree-{id}-{started}")
}

/// The command as a tree: the program is made suspended, with no window
/// and no console shared with this program ([`NO_WINDOW`]), and is put in a
/// job of its own ([`InAJob`]), which every process it starts joins and none
/// may leave, so ending the job ends them all, the program itself among
/// them.
pub(crate) fn tree_command(command: Command) -> CommandWrap {
    let mut wrap = CommandWrap::from(command);
    wrap.wrap(CreationFlags(NO_WINDOW | SUSPENDED));
    wrap.wrap(InAJob);
    wrap
}

/// Puts a program made suspended in a job named for it ([`job_name`]),
/// gives the program a handle to its job, so the name lasts while it runs,
/// though this program end; then lets it run. A program that cannot be put
/// in its job is ended, and does not start.
#[derive(Clone, Copy, Debug)]
struct InAJob;

impl CommandWrapper for InAJob {
    fn wrap_child(
        &mut self,
        mut child: Box<dyn ChildWrapper>,
        _core: &CommandWrap,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        match put_in_a_job(child.as_ref()) {
            Ok(job) => Ok(Box::new(Jobbed { child, job })),
            Err(err) => {
                // A program that never ran; when even its end is refused,
                // the error that matters is why it was not put in its job.
                let _ended = child.start_kill().and_then(|()| child.wait());
                Err(err)
            }
        }
    }
}

/// The job of the suspended program `child`, made, holding it, given to it,
/// and the program let run.
fn put_in_a_job(child: &dyn ChildWrapper) -> io::Result<calls::Job> {
    let process = child
        .process_handle()
        .ok_or_else(|| io::Error::other("the program was started with no handle to it"))?;
    let started = seconds(calls::made(process)?)
        .ok_or_else(|| io::Error::other("Windows gave the program no time it was made"))?;
    let job = calls::Job::make(&job_name(child.id(), started))?;
    job.take(process)?;
    job.give_to(process)?;
    resume_process(process)?;
    Ok(job)
}

/// A program in its job: ending it ends the job.
#[derive(Debug)]
struct Jobbed {
    child: Box<dyn ChildWrapper>,
    job: calls::Job,
}

impl ChildWrapper for Jobbed {
    fn inner(&self) -> &dyn ChildWrapper {
        self.child.as_ref()
    }

    fn inner_mut(&mut self) -> &mut dyn ChildWrapper {
        self.child.as_mut()
    }

    fn into_inner(self: Box<Self>) -> Box<dyn ChildWrapper> {
        self.child
    }

    fn process_handle(&self) -> Option<BorrowedHandle<'_>> {
        self.child.process_handle()
    }

    fn start_kill(&mut self) -> io::Result<()> {
        self.job.end()
    }
}

/// Ends the job, and with it the program and all it started: the job does
/// not let a process leave it, so the program cannot escape.
pub(crate) fn end_tree(child: &mut dyn ChildWrapper) -> io::Result<()> {
    child.start_kill()
}

// A process known again ------------------------------------------------

/// Seconds between 1601-01-01, where Windows counts from, and 1970-01-01.
const EPOCH_GAP: u64 = 11_644_473_600;

/// When a process was made, in whole seconds since the Unix epoch, from
/// Windows' count of 100-nanosecond steps since 1601, rounded down: the
/// time `sysinfo` gives as a process's start, so it compares with what
/// [`crate::Known::started`] said.
fn seconds(made: u64) -> Option<u64> {
    start_time((made / 10_000_000).saturating_sub(EPOCH_GAP))
}

/// The process `id` held open while it runs: none when no process of this
/// id is there, or when it has ended and Windows keeps it only because
/// something still holds a handle to it (its exit code is set, and a wait on
/// it returns at once). Holding it keeps its id from being given to another
/// while it is used. This is the one place where a process that has ended
/// is told from one that runs: [`ended`] and [`end_known`] both ask it.
fn running(id: u32) -> io::Result<Option<Process>> {
    let process = match Process::open(id) {
        Ok(process) => process,
        // Windows answers an id no process has as a wrong parameter.
        Err(err) if err.kind() == io::ErrorKind::InvalidInput => return Ok(None),
        Err(err) => return Err(err),
    };
    if process.has_ended()? {
        Ok(None)
    } else {
        Ok(Some(process))
    }
}

/// A process the table lists has ended when [`running`] finds it ended.
/// One this account may not open cannot be asked, and is taken as the
/// table says it is: there.
pub(crate) fn ended(id: u32, _listed: &sysinfo::Process) -> bool {
    matches!(running(id), Ok(None))
}

/// When the process `id` started, in whole seconds since the Unix epoch:
/// Windows keeps the time a process was made itself, so two looks at one
/// process read the same.
pub(crate) fn started(_id: u32, listed: &sysinfo::Process) -> Option<u64> {
    start_time(listed.start_time())
}

/// Ends the process `id` that started at `started`, with all it started:
/// it was started as a tree, so it and every process it started are in a
/// job named for it ([`job_name`]), which it holds open while it runs, and
/// ending the job ends them all, a process whose parent has ended among
/// them.
///
/// The process is held open first, while it runs ([`running`]), which keeps
/// its id from being given to another, and its start compared with
/// `started`; only then is its job opened by name. One that has ended, even
/// while something still holds it, is not the one known, and nothing is
/// ended in its name. A process that runs and has no job of that name was not
/// started as a tree by this part, or closed what this part gave it: it is
/// ended alone, and the error says what it started was not found.
pub(crate) fn end_known(id: u32, started: u64) -> io::Result<()> {
    let Some(root) = running(id)? else {
        return Err(not_the_one());
    };
    if seconds(root.made()?) != Some(started) {
        return Err(not_the_one());
    }
    match calls::Job::open(&job_name(id, started)) {
        Ok(job) => job.end(),
        // A process that ended meanwhile took its job's name with it.
        Err(_) if root.has_ended().unwrap_or(false) => Err(not_the_one()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            root.end()?;
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the process was ended alone: no job holds what it started",
            ))
        }
        Err(err) => Err(err),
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

/// This account, as the user of this process's own token.
fn account() -> io::Result<Sid> {
    Sid::read(&calls::this_account()?)
        .ok_or_else(|| io::Error::other("Windows gave this account's identifier, not whole"))
}

/// A new file made with a protected access list of one entry, full control
/// for this account, and this account as owner, in the one call that makes
/// it (`calls::create_file`). The list is read back from the new file's
/// handle before the file is handed out: a device that keeps no access list
/// (FAT, exFAT) takes the list and drops it. A file that fails the reading
/// back is deleted through its handle; nothing was written in it.
pub(crate) fn make_private_file(path: &Path) -> io::Result<File> {
    let account = account()?;
    let file = calls::create_file(path, &Descriptor::only(&account, Kind::File))?;
    match judged(&file, &account, path, Kind::File) {
        Ok(()) => Ok(file),
        Err(err) => {
            // When even the delete is refused, the file stays, empty.
            let _deleted = calls::delete_when_closed(&file);
            Err(err)
        }
    }
}

/// Each missing folder made with a protected access list of one entry,
/// full control for this account, that goes to what is made inside; then
/// the folder itself checked through its handle and, when it is open to
/// others, narrowed to that list, which Windows passes on to what inside
/// takes its entries from it, as Unix narrows a folder's mode.
pub(crate) fn make_private_folder(path: &Path) -> io::Result<()> {
    let account = account()?;
    let descriptor = Descriptor::only(&account, Kind::Folder);
    let whole = std::path::absolute(path)?;
    let missing: Vec<&Path> = whole
        .ancestors()
        .take_while(|folder| {
            matches!(fs::symlink_metadata(folder), Err(err) if err.kind() == io::ErrorKind::NotFound)
        })
        .collect();
    for folder in missing.into_iter().rev() {
        match calls::create_folder(folder, &descriptor) {
            // One made between the look and here is checked below.
            Err(err) if err.kind() != io::ErrorKind::AlreadyExists => return Err(err),
            _ => {}
        }
    }
    let folder = opened(&whole, Kind::Folder, READ)?;
    if judged(&folder, &account, &whole, Kind::Folder).is_ok() {
        return Ok(());
    }
    drop(folder);
    let folder = opened(&whole, Kind::Folder, READ | CHANGE)?;
    calls::write_descriptor(&folder, &descriptor)?;
    judged(&folder, &account, &whole, Kind::Folder)
}

/// One new folder made with the protected access list of one entry that
/// goes to what is made inside, in the call that makes it, which takes no
/// folder that is there; then read back through its handle.
pub(crate) fn make_new_private_folder(path: &Path) -> io::Result<()> {
    let account = account()?;
    calls::create_folder(path, &Descriptor::only(&account, Kind::Folder))?;
    let folder = opened(path, Kind::Folder, READ)?;
    judged(&folder, &account, path, Kind::Folder)
}

/// `READ_CONTROL | FILE_READ_ATTRIBUTES`: the owner, the access list and
/// what kind of thing it is may be read.
const READ: u32 = READ_CONTROL | FILE_READ_ATTRIBUTES;
/// `WRITE_DAC | WRITE_OWNER`: the access list and the owner may be set.
const CHANGE: u32 = WRITE_DAC | WRITE_OWNER;
/// `FILE_FLAG_OPEN_REPARSE_POINT`: a link or a junction at the path is
/// opened itself, never followed, so it is told and refused; and
/// `FILE_FLAG_BACKUP_SEMANTICS`, which a folder needs to be opened, so a
/// folder at a file's path is told and refused too. A link or a junction in
/// the path above is followed: what keeps the secret is the access list of
/// the thing at the end, read through its own handle.
const AT_THE_PATH: u32 = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS;

/// The thing at `path`, opened with `access` (or to be read, when none),
/// when it is a plain thing of `kind`: never a link or a junction itself.
fn opened(path: &Path, kind: Kind, access: u32) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).custom_flags(AT_THE_PATH);
    if access != 0 {
        options.access_mode(access);
    }
    let file = options.open(path)?;
    let found = file.metadata()?.file_type();
    if found.is_symlink() {
        return Err(refused(path, kind, Cause::Link, None));
    }
    let plain = match kind {
        Kind::File => found.is_file(),
        Kind::Folder => found.is_dir(),
    };
    if !plain {
        return Err(refused(path, kind, Cause::NotPlain, None));
    }
    Ok(file)
}

/// Whether the thing `file` holds open, at `path`, is left to `account`
/// alone, read through its handle; when it is not, an error that holds a
/// [`NotPrivate`].
fn judged(file: &File, account: &Sid, path: &Path, kind: Kind) -> io::Result<()> {
    let fault = match access::judge(&calls::read_descriptor(file)?, account, kind) {
        Ok(()) => return Ok(()),
        Err(fault) => fault,
    };
    let cause = match fault {
        Fault::FromAbove => Cause::TakenFromAbove,
        Fault::Owner => Cause::AnotherOwner,
        Fault::Unreadable => {
            return Err(io::Error::other(format!(
                "Windows gave an access list of {} that cannot be read",
                shown(path).display()
            )));
        }
        Fault::NoList | Fault::Listed(_) | Fault::NotPassedDown => Cause::OpenToOthers,
    };
    Err(refused(path, kind, cause, Some((&fault, account))))
}

/// The refusal of `path`, a thing of `kind`, for `cause`, with the
/// `icacls` line that mends it when the fault read from its access list
/// says one does.
fn refused(path: &Path, kind: Kind, cause: Cause, read: Option<(&Fault, &Sid)>) -> io::Error {
    let shown = shown(path);
    let shown = shown.display();
    let thing = match kind {
        Kind::File => "file",
        Kind::Folder => "folder",
    };
    let reason = match (cause, read.map(|(fault, _)| fault)) {
        (Cause::Link, _) => format!(
            "{shown} is itself a link or a junction, so the {thing} it leads to is not the one \
             checked; give the path of the {thing} itself"
        ),
        (Cause::NotPlain, _) => format!("{shown} is not a plain {thing}"),
        (Cause::AnotherOwner, _) => {
            format!("another account owns {shown}, and an owner may let others open it")
        }
        (Cause::TakenFromAbove, _) => format!(
            "other accounts on this device can open {shown}: its access list takes entries for \
             them from the folder above"
        ),
        (_, Some(Fault::NoList)) => format!(
            "every account on this device can open {shown}: it has no access list, as on a drive \
             that keeps none (FAT or exFAT)"
        ),
        (_, Some(Fault::NotPassedDown)) => format!(
            "what is made in {shown} would be open to other accounts: its access list does not \
             pass this account's entry down"
        ),
        _ => format!(
            "other accounts on this device can open {shown}: its access list has entries for them"
        ),
    };
    let fix = read.and_then(|(fault, account)| icacls(path, kind, fault, account));
    NotPrivate::because(cause, reason, fix).into_error()
}

/// The `icacls` line that leaves `path` to `account` alone, when a line
/// mends `fault`: the entries taken from above dropped, full control given
/// to the account, and each entry given to another directly removed; or the
/// account made the owner. The account is named by its SID, so no other
/// account of the same name is ever meant.
fn icacls(path: &Path, kind: Kind, fault: &Fault, account: &Sid) -> Option<String> {
    let rights = match kind {
        Kind::File => "F",
        Kind::Folder => "(OI)(CI)F",
    };
    let shown = shown(path);
    let shown = shown.display();
    match fault {
        Fault::Owner => Some(format!("icacls \"{shown}\" /setowner \"*{account}\"")),
        Fault::FromAbove | Fault::NotPassedDown => Some(format!(
            "icacls \"{shown}\" /inheritance:r /grant:r \"*{account}:{rights}\""
        )),
        Fault::Listed(others) => {
            let mut line =
                format!("icacls \"{shown}\" /inheritance:r /grant:r \"*{account}:{rights}\"");
            if !others.is_empty() {
                line.push_str(" /remove:g");
                for other in others {
                    line.push_str(&format!(" \"*{other}\""));
                }
            }
            Some(line)
        }
        Fault::NoList | Fault::Unreadable => None,
    }
}

/// The file opened to be read, never through a link or a junction at its
/// path; then the owner and the access list of that same open file read
/// through its handle, so the file checked is the file read.
pub(crate) fn open_private_file(path: &Path) -> io::Result<File> {
    let account = account()?;
    let file = opened(path, Kind::File, 0)?;
    judged(&file, &account, path, Kind::File)?;
    Ok(file)
}

/// Whether the file or folder at `path`, opened as it is and read through
/// its handle, is left to this account alone.
pub(crate) fn is_private(path: &Path) -> io::Result<bool> {
    let account = account()?;
    let kind = if fs::symlink_metadata(path)?.is_dir() {
        Kind::Folder
    } else {
        Kind::File
    };
    match opened(path, kind, READ).and_then(|file| judged(&file, &account, path, kind)) {
        Ok(()) => Ok(true),
        Err(err) if NotPrivate::of(&err).is_some() => Ok(false),
        Err(err) => Err(err),
    }
}

/// `path` as a person writes it: a path in Windows' verbatim form, as the
/// standard library's `canonicalize` gives it, without that form's start,
/// which a person never types; any other path as it is.
fn shown(path: &Path) -> PathBuf {
    ordinary(path).unwrap_or_else(|| path.to_path_buf())
}

/// A path in the verbatim form of a lettered disk (`\\?\C:\…`) or of a
/// share (`\\?\UNC\server\share\…`) written in the ordinary form (`C:\…`,
/// `\\server\share\…`), name for name; none for a path in any other form.
/// Whether the ordinary form reads as the same path is [`fits`]'s.
fn ordinary(path: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return None;
    };
    let mut plain = match prefix.kind() {
        Prefix::VerbatimDisk(drive) => PathBuf::from(format!("{}:\\", char::from(drive))),
        Prefix::VerbatimUNC(server, share) => {
            let mut plain = PathBuf::from(r"\\");
            plain.push(server);
            plain.push(share);
            plain
        }
        _ => return None,
    };
    plain.extend(parts.filter(|part| *part != Component::RootDir));
    Some(plain)
}

/// The longest path, in UTF-16 units, the ordinary form holds for every
/// program: `MAX_PATH`, 260, less the ending zero.
const LONGEST_ORDINARY: usize = 259;

/// The names the ordinary form takes as a device, whatever follows a dot.
const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

/// Whether the ordinary form of a path reads as the path it was made from:
/// it is shorter than [`LONGEST_ORDINARY`], and no name in it is one that
/// form reads otherwise. That form drops a dot or a space at a name's end,
/// takes `CON`, `NUL`, `COM1` and the like as devices, and reads `/`, `:`
/// and the other marks Windows keeps out of names as marks; the verbatim
/// form reads each name as it is.
fn fits(plain: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt as _;
    if plain.as_os_str().encode_wide().count() > LONGEST_ORDINARY {
        return false;
    }
    plain.components().all(|part| match part {
        Component::Normal(name) => {
            let name = String::from_utf16_lossy(&name.encode_wide().collect::<Vec<u16>>());
            plain_name(&name)
        }
        _ => true,
    })
}

/// Whether a name holds `mark`: Windows keeps the control characters and
/// `<`, `>`, `:`, `"`, `/`, `\`, `|`, `?` and `*` out of names; a `:` in an
/// ordinary path names a part of a file, not a file of that name.
pub(crate) fn name_holds(mark: char) -> bool {
    !(mark < ' ' || matches!(mark, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
}

/// Whether the ordinary form reads the name `name` as written.
fn plain_name(name: &str) -> bool {
    let marked = !name.chars().all(name_holds);
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let numbered = |start: &str| {
        let mut last = stem.chars().skip(3);
        stem.get(..3)
            .is_some_and(|head| head.eq_ignore_ascii_case(start))
            && last
                .next()
                .is_some_and(|c| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³'))
            && last.next().is_none()
    };
    let device = DEVICES
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
        || numbered("COM")
        || numbered("LPT");
    !(marked || device || name.ends_with('.') || name.ends_with(' '))
}

// A path made real ------------------------------------------------------

/// The real path as the programs this one starts read it: the standard
/// library gives every real path in the verbatim form (`\\?\C:\…`), which
/// `git`, `sh`, `node` and most other programs do not read. It is written
/// in the ordinary form when that form [`fits`], and stays verbatim when
/// it must: then no program that cannot read it could have read it at all.
pub(crate) fn readable(real: PathBuf) -> PathBuf {
    match ordinary(&real) {
        Some(plain) if fits(&plain) => plain,
        _ => real,
    }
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

// A command made runnable ----------------------------------------------

/// Windows runs a file by its name's ending, not by a mark on the file, so
/// nothing is asked of it and nothing changes.
pub(crate) fn mark_runnable(_path: &Path) -> io::Result<()> {
    Ok(())
}

// What a program started here needs of the environment -----------------

/// The search path and the endings of a program on it; `SystemRoot`,
/// without which a program cannot open a socket, and `ComSpec`, the
/// command shell; the folders for temporary files; and the person's
/// folder, which Windows' own `HOME` is.
pub(crate) const KEPT: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SystemRoot",
    "ComSpec",
    "TEMP",
    "TMP",
    "USERPROFILE",
];

// A command that could not be launched --------------------------------

/// A status for a command that could not be launched: Windows reads a
/// status whose code is the process's exit code, so `1` is a process that
/// exited with code 1.
pub(crate) fn failed_status() -> ExitStatus {
    use std::os::windows::process::ExitStatusExt;
    ExitStatus::from_raw(1)
}
