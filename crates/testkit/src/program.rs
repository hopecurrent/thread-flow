// SPDX-License-Identifier: LicenseRef-Proprietary
//! A program a test can run, made from a script's text; whether a process a
//! script started is still there; and a running program asked to stop as a
//! person asks it.
//!
//! **Decision 0025, the table's last row; `design/notes/2026-12-17-every-
//! system.md`, rule 8.** The decision puts this in the system part, with the
//! test kit as its caller. It is here until the part takes it, written as
//! the part writes a thing it offers: what is the same on every system once,
//! and what differs in one function for each system with one signature. It
//! moves into `crates/system` as one file. Outside it and the part's own
//! tests, no test names a system, writes a `#!`, or sets a mode.
//!
//! - **A program** ([`program`]) is the script's text after a first line
//!   `#!/bin/sh`, in the file the test names. Each system then has a file it
//!   starts as it starts any program, and [`program`] gives its place: on
//!   Unix the script itself, given an execute bit; on Windows, which starts
//!   only a file whose name ends `.exe`, a launcher beside the script named
//!   as the script and `.exe`, which runs the script by `sh` with the
//!   arguments it was handed (`launcher/main.rs`). So the server starts a
//!   test's `stol` as it starts the real one, by its place, as a tree, and
//!   the system knows it again by the command line it was started with. The
//!   script file stays a script on both systems, so a `stol` that runs a
//!   leaf file by `sh` on Windows runs it too.
//! - **A process a script started** is named by the id the script's `sh`
//!   gave it (`$$`, `$!`), and [`alive`] asks a `sh` whether it is still
//!   there: the ids a `sh` gives are the ones a `sh` knows, on every system.
//!   A process the test or the server started itself is known by the
//!   system's id, through `thread_flow_system::known`.
//! - **A program asked to stop** ([`stoppable`], [`ask_to_stop`]) is told
//!   the way a person tells it: on Unix a request to terminate, `SIGTERM`;
//!   on Windows Ctrl-Break, sent to the program's own process group, which
//!   it was started in for that.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Writes `script` as a program a test can run at `path`, read by `sh` on
/// every system, and gives the place the system starts it by: started by
/// the server as `stol` is, by a `stol` as a leaf file is, or by `sh`.
///
/// `path` is the program's name, as a test or the server names it: with
/// the ending this system gives a program (`stol.exe` on Windows), or with
/// none. The script is at that name without the ending.
///
/// # Panics
///
/// When the file cannot be written or made a program: the test cannot go
/// on.
#[must_use]
pub fn program(path: impl AsRef<Path>, script: &str) -> PathBuf {
    let (script_at, started_by) = this::places(path.as_ref());
    if let Some(folder) = script_at.parent() {
        std::fs::create_dir_all(folder).expect("the program's folder can be made");
    }
    std::fs::write(&script_at, format!("#!/bin/sh\n{script}")).expect("the script can be written");
    this::runnable(&script_at, &started_by).expect("the script can be made a program");
    started_by
}

/// `path` as one word of a `sh` line, quoted so that nothing in it is read
/// by `sh`: a path on Windows holds `\`, which `sh` reads unquoted.
#[must_use]
pub fn word(path: impl AsRef<Path>) -> String {
    let path = path.as_ref().to_string_lossy();
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// Whether the process `id`, as a script's `sh` gave it, is still there: a
/// `sh` is asked, with `kill -0`, which sends nothing.
#[must_use]
pub fn alive(id: &str) -> bool {
    let id = id.trim();
    !id.is_empty()
        && Command::new("sh")
            .args(["-c", r#"kill -0 "$1" 2>/dev/null"#, "sh", id])
            .stdin(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
}

/// Waits, for [`GONE_WITHIN`] at most, until the process `id`, as a
/// script's `sh` gave it, is gone, and says whether it went.
#[must_use]
pub fn gone(id: &str) -> bool {
    let began = Instant::now();
    while alive(id) {
        if began.elapsed() >= GONE_WITHIN {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// How long [`gone`] waits for a process that was just ended to go.
pub const GONE_WITHIN: Duration = Duration::from_secs(5);

/// Ends the process `id`, as a script's `sh` gave it, at once: what a test
/// leaves behind when it fails.
pub fn end(id: &str) {
    drop(
        Command::new("sh")
            .args(["-c", r#"kill -KILL "$1" 2>/dev/null"#, "sh", id.trim()])
            .stdin(Stdio::null())
            .status(),
    );
}

/// The command that starts `program` so that [`ask_to_stop`] can reach it.
#[must_use]
pub fn stoppable(program: impl AsRef<OsStr>) -> Command {
    this::stoppable(program.as_ref())
}

/// Asks the running program `child`, started by [`stoppable`], to stop, as
/// a person would.
///
/// # Errors
///
/// When the request could not be sent.
pub fn ask_to_stop(child: &Child) -> io::Result<()> {
    if this::ask_to_stop(child.id())? {
        Ok(())
    } else {
        Err(io::Error::other("the request to stop could not be sent"))
    }
}

#[cfg(unix)]
mod this {
    use std::ffi::OsStr;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    /// The script is the program, at the name given.
    pub(super) fn places(path: &Path) -> (PathBuf, PathBuf) {
        (path.to_path_buf(), path.to_path_buf())
    }

    /// The script given an execute bit: a file Unix runs as it is.
    pub(super) fn runnable(script: &Path, _started_by: &Path) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755))
    }

    /// The program as it is: a request to terminate reaches it by its id.
    pub(super) fn stoppable(program: &OsStr) -> Command {
        Command::new(program)
    }

    /// `SIGTERM`, sent by `kill`.
    pub(super) fn ask_to_stop(id: u32) -> io::Result<bool> {
        Command::new("kill")
            .args(["-TERM", &id.to_string()])
            .stdin(Stdio::null())
            .status()
            .map(|status| status.success())
    }
}

#[cfg(windows)]
mod this {
    use std::ffi::{OsStr, OsString};
    use std::io;
    use std::os::windows::process::CommandExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    /// The launcher `build.rs` built.
    const LAUNCHER: &str = env!("TESTKIT_LAUNCHER");

    /// The launcher copied beside the script, as the script's name and
    /// `.exe`: a file Windows starts, which runs the script by `sh`.
    pub(super) fn runnable(_script: &Path, started_by: &Path) -> io::Result<()> {
        std::fs::copy(LAUNCHER, started_by).map(drop)
    }

    /// The script at the name without `.exe`, and the program at the name
    /// and `.exe`, whether the name was given with the ending or without.
    pub(super) fn places(path: &Path) -> (PathBuf, PathBuf) {
        let ends_exe = path
            .extension()
            .is_some_and(|ending| ending.eq_ignore_ascii_case("exe"));
        if ends_exe {
            (path.with_extension(""), path.to_path_buf())
        } else {
            let mut name = OsString::from(path.as_os_str());
            name.push(".exe");
            (path.to_path_buf(), PathBuf::from(name))
        }
    }

    /// `CREATE_NEW_PROCESS_GROUP`: the group Ctrl-Break is sent to.
    const OWN_GROUP: u32 = 0x0000_0200;
    /// `CREATE_NO_WINDOW`: a console of its own, not shown. A program with
    /// no console hears no Ctrl-Break.
    const OWN_CONSOLE: u32 = 0x0800_0000;

    /// The program in a process group of its own, with a console of its
    /// own that the sender attaches to.
    pub(super) fn stoppable(program: &OsStr) -> Command {
        let mut command = Command::new(program);
        command.creation_flags(OWN_GROUP | OWN_CONSOLE);
        command
    }

    /// The sender: it leaves its own console, attaches to the program's,
    /// ignores Ctrl-C there, and sends Ctrl-Break (`1`) to the program's
    /// group, whose id is the program's. No safe call of this workspace
    /// sends one, so PowerShell, which every Windows has, sends it with
    /// Windows' own calls.
    const SEND: &str = r#"
$id = [uint32]$args[0]
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class CtrlBreak {
    [DllImport("kernel32.dll")] public static extern bool FreeConsole();
    [DllImport("kernel32.dll")] public static extern bool AttachConsole(uint id);
    [DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool add);
    [DllImport("kernel32.dll")] public static extern bool GenerateConsoleCtrlEvent(uint ctrl, uint group);
}
'@
[void][CtrlBreak]::FreeConsole()
if (-not [CtrlBreak]::AttachConsole($id)) { exit 2 }
[void][CtrlBreak]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
if (-not [CtrlBreak]::GenerateConsoleCtrlEvent(1, $id)) { exit 3 }
"#;

    /// Ctrl-Break, sent to the program's group on its console.
    pub(super) fn ask_to_stop(id: u32) -> io::Result<bool> {
        Command::new("powershell")
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!("& {{{SEND}}} {id}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
    }
}
