// SPDX-License-Identifier: LicenseRef-Proprietary
//! The `PATH` of the person's login shell, for an app a Mac started.
//!
//! An app opened from Finder or the Dock is given launchd's `PATH`, which
//! holds the system's folders alone, so nothing the person installed is
//! found: not the Node program the core runs scripts with. The login shell
//! knows the person's own, and is asked for it, as editors on a Mac do.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use thread_flow_system::Tree;

/// The `PATH` launchd gives an app.
const LAUNCHD: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// What stands before the `PATH` on its line: a start-up file may print
/// lines of its own.
const MARK: &str = "thread-flow-path=";

/// The `PATH` to start again with: the one `shell` sets up, when `path` is
/// launchd's and the shell's is another. Nothing when the shell does not say
/// within `limit`.
#[must_use]
pub fn path_for(path: Option<&str>, shell: Option<&Path>, limit: Duration) -> Option<String> {
    if path != Some(LAUNCHD) {
        return None;
    }
    asked(shell?, limit).filter(|found| !found.is_empty() && found != LAUNCHD)
}

/// What `shell` says its `PATH` is, started as a login shell that reads
/// every start-up file. It is stopped once it has said so, or at `limit`,
/// with all that it started: it is started as a tree, so a start-up file
/// that started a program leaves none running.
fn asked(shell: &Path, limit: Duration) -> Option<String> {
    let mut command = Command::new(shell);
    command
        .arg("-ilc")
        .arg(format!("printf '\\n{MARK}%s\\n' \"$PATH\""))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = Tree::start(command)
        .inspect_err(|err| eprintln!("thread-flow: the login shell did not start: {err}"))
        .ok()?;
    let out = child.take_output()?;
    let (tell, told) = mpsc::channel();
    // A thread of its own, since a read has no time limit.
    thread::spawn(move || {
        let said = BufReader::new(out)
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix(MARK).map(String::from));
        // The receiver is gone once the limit has passed.
        drop(tell.send(said));
    });
    let said = told.recv_timeout(limit).ok().flatten();
    if let Err(err) = child.end().and_then(|()| child.wait().map(drop)) {
        eprintln!("thread-flow: the login shell could not be stopped: {err}");
    }
    said
}
