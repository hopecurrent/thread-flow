// SPDX-License-Identifier: LicenseRef-Proprietary
//! The runner port's adapter: each of a card's local scripts runs
//! in the card's working folder, inside the sandbox runtime. It reads that
//! folder and the folders the command line names, and nothing else of the
//! person's home; it writes only in that folder and in one for its temporary
//! files, which goes when it ends; it reaches no network. It gets a clean environment, so no key reaches it, and a time
//! limit. Its end comes back through `report`, on a thread of its own.
//!
//! One file outside those walls may be run: the `stol` binary of the pinned
//! release, when it is in the data folder, since a weave's folder checks itself
//! with `stol check` and `stol test` (`PROG-script-stol`,
//! `specs/04-server.md`; `design/seams/weaves.md`, "Running a weave").

use serde_json::json;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use thread_flow_ports::Runner;
use thread_flow_ports::host::Outcome;

/// The folder under the data folder that holds each script's sandbox
/// settings.
pub const SETTINGS_FOLDER: &str = "script-sandbox";

/// The longest a script runs before it is stopped.
pub const TIME_LIMIT: Duration = Duration::from_secs(10 * 60);

/// The most bytes of a script's output an answer carries: the end of it.
pub const OUTPUT_BYTES: usize = 16 * 1024;

/// The environment a script gets, by name, from the program's own; every
/// other name is left out.
pub const KEPT: [&str; 6] = ["PATH", "HOME", "LANG", "CARGO_HOME", "RUSTUP_HOME", "TERM"];

/// Git's settings for a script: none. Git ends when a settings file is
/// there that it may not read, and the person's is in the home the sandbox
/// closes (`PROG-script-git`).
const GIT: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// The status a shell ends with when it does not find the program it was
/// asked for.
const NOT_FOUND: i32 = 127;

/// Where a script's end goes: the card, the question, and how it ended.
pub type Report = Arc<dyn Fn(u64, u64, Outcome) + Send + Sync>;

/// The sandbox's settings for one script: the person's home closed, except
/// `folder`, `temporary`, and `reads`; writes only in `folder` and
/// `temporary`, which holds its temporary files; no network.
#[must_use]
pub fn settings(
    home: Option<&Path>,
    folder: &Path,
    temporary: &Path,
    reads: &[PathBuf],
) -> serde_json::Value {
    let text = |path: &Path| path.display().to_string();
    let mut open = vec![text(folder), text(temporary)];
    open.extend(reads.iter().map(|path| text(path)));
    json!({
        "network": { "allowedDomains": [], "deniedDomains": [] },
        "filesystem": {
            "denyRead": home.map(text).into_iter().collect::<Vec<_>>(),
            "allowRead": open,
            "allowWrite": [text(folder), text(temporary)],
            "denyWrite": [],
        },
    })
}

/// The `stol` binary a script may run: the one kept at `kept`, when a file
/// is there now (`PROG-script-stol`).
#[must_use]
pub fn stol_here(kept: Option<&Path>) -> Option<&Path> {
    kept.filter(|kept| kept.is_file())
}

/// What a script may read: `reads`, and the one file `stol` when it is
/// there (`PROG-script-stol`).
#[must_use]
pub fn reads_with(reads: &[PathBuf], stol: Option<&Path>) -> Vec<PathBuf> {
    let mut reads = reads.to_vec();
    reads.extend(stol.map(Path::to_path_buf));
    reads
}

/// The `PATH` a script gets: the server's own, and at its end the folder
/// that holds `stol` when it is there, so that the folder's own tools win
/// (`PROG-script-stol`).
#[must_use]
pub fn path_with(path: Option<&OsStr>, stol: Option<&Path>) -> Option<OsString> {
    let Some(folder) = stol.and_then(Path::parent) else {
        return path.map(OsStr::to_os_string);
    };
    let mut with = path
        .filter(|path| !path.is_empty())
        .map(OsStr::to_os_string)
        .unwrap_or_default();
    if !with.is_empty() {
        with.push(":");
    }
    with.push(folder);
    Some(with)
}

/// What to do when a script asked for `stol` and the shell did not find it:
/// one line, for the end of the script's output. None when `stol` is there,
/// when the script named no `stol`, or when it ended another way.
#[must_use]
pub fn stol_note(words: &[String], code: Option<i32>, here: bool) -> Option<String> {
    let asked = words
        .iter()
        .flat_map(|word| word.split_whitespace())
        .any(|word| word == crate::stol::BINARY);
    (asked && !here && code == Some(NOT_FOUND)).then(|| {
        String::from(
            "stol is not on this device: run `cargo xtask stol`, then run the script again",
        )
    })
}

/// The end of `bytes` as text, at most [`OUTPUT_BYTES`], cut at a
/// character's edge.
#[must_use]
pub fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    if text.len() <= OUTPUT_BYTES {
        return text.into_owned();
    }
    let mut start = text.len() - OUTPUT_BYTES;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("(the start was left out)\n{}", &text[start..])
}

/// Runs scripts inside the sandbox runtime.
pub struct ScriptRunner {
    node: PathBuf,
    runtime: PathBuf,
    settings: PathBuf,
    reads: Vec<PathBuf>,
    /// Where the `stol` binary of the pinned release is kept, when there is a
    /// pin. Each script looks there as it starts (`PROG-script-stol`).
    stol: Option<PathBuf>,
    limit: Duration,
    report: Report,
}

impl ScriptRunner {
    /// A runner that starts `node` on the sandbox runtime at `runtime`,
    /// keeps each script's settings under `settings`, lets each read
    /// `reads`, and stops each after `limit`.
    #[must_use]
    pub fn new(
        node: PathBuf,
        runtime: PathBuf,
        settings: PathBuf,
        reads: Vec<PathBuf>,
        limit: Duration,
        report: Report,
    ) -> ScriptRunner {
        ScriptRunner {
            node,
            runtime,
            settings,
            reads,
            stol: None,
            limit,
            report,
        }
    }

    /// The same runner, whose scripts may run the `stol` binary kept at
    /// `kept` whenever a file is there (`PROG-script-stol`).
    #[must_use]
    pub fn with_stol(mut self, kept: Option<PathBuf>) -> ScriptRunner {
        self.stol = kept;
        self
    }
}

/// What a pipe gave, and why it stopped early when it did.
pub(crate) type Drained = (Vec<u8>, Option<io::Error>);

/// Reads all of a pipe on a thread of its own, so neither pipe fills. A
/// pipe that breaks gives what it gave so far, with why it broke.
pub(crate) fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Drained> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let broke = pipe.and_then(|mut pipe| pipe.read_to_end(&mut bytes).err());
        (bytes, broke)
    })
}

/// Stops the script and everything it started: the script leads a process
/// group of its own, and a child left running would hold its output open.
/// Adds to `notes` each step the system refused.
pub(crate) fn stop_all(child: &mut Child, notes: &mut Vec<String>) {
    #[cfg(unix)]
    {
        let group = format!("-{}", child.id());
        match Command::new("/bin/kill")
            .args(["-KILL", "--", &group])
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => notes.push(format!("its process group was not killed: {status}")),
            Err(err) => notes.push(format!("its process group was not killed: {err}")),
        }
    }
    if let Err(err) = child.kill() {
        notes.push(format!("it was not killed: {err}"));
    }
}

/// Waits for `child` until `limit`, stopping it then. The exit status, or
/// none when it was stopped or ended by a signal; whether it was stopped;
/// and adds to `notes` each step the system refused.
pub(crate) fn wait(
    child: &mut Child,
    limit: Duration,
    notes: &mut Vec<String>,
) -> (Option<i32>, bool) {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (status.code(), false),
            Ok(None) if started.elapsed() >= limit => {
                stop_all(child, notes);
                if let Err(err) = child.wait() {
                    notes.push(format!("its end could not be waited for: {err}"));
                }
                return (None, true);
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(err) => {
                notes.push(format!("its end could not be waited for: {err}"));
                return (None, false);
            }
        }
    }
}

/// What one pipe's thread gave, with a note when the pipe broke or its
/// thread did.
fn drained(pipe: thread::JoinHandle<Drained>, name: &str, notes: &mut Vec<String>) -> Vec<u8> {
    match pipe.join() {
        Ok((bytes, None)) => bytes,
        Ok((bytes, Some(err))) => {
            notes.push(format!("its {name} broke off: {err}"));
            bytes
        }
        Err(_) => {
            notes.push(format!("its {name} could not be read"));
            Vec::new()
        }
    }
}

impl Runner for ScriptRunner {
    fn start(&mut self, card: u64, id: u64, folder: &Path, words: &[String]) -> io::Result<()> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let stol = stol_here(self.stol.as_deref());
        let here = stol.is_some();
        let path = path_with(std::env::var_os("PATH").as_deref(), stol);
        fs::create_dir_all(&self.settings)?;
        let file = self.settings.join(format!("card-{card}-{id}.json"));
        let temporary = self.settings.join(format!("card-{card}-{id}"));
        fs::create_dir_all(&temporary)?;
        let reads = reads_with(&self.reads, stol);
        let walls = settings(home.as_deref(), folder, &temporary, &reads);
        fs::write(&file, walls.to_string())?;
        let mut command = Command::new(&self.node);
        command
            .arg(&self.runtime)
            .arg("--settings")
            .arg(&file)
            // What follows is the script's, never the runtime's options.
            .arg("--")
            .args(words)
            .current_dir(folder)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // The runtime hands this to the script as its `TMPDIR`.
        command.env("CLAUDE_CODE_TMPDIR", &temporary);
        command.envs(GIT);
        for name in KEPT {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        if let Some(path) = path {
            command.env("PATH", path);
        }
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn()?;
        let out = drain(child.stdout.take());
        let err = drain(child.stderr.take());
        let limit = self.limit;
        let report = Arc::clone(&self.report);
        let words = words.to_vec();
        thread::spawn(move || {
            let mut notes = Vec::new();
            let (code, stopped) = wait(&mut child, limit, &mut notes);
            let mut bytes = drained(out, "output", &mut notes);
            bytes.extend(drained(err, "error output", &mut notes));
            let mut output = tail(&bytes);
            if stopped {
                output.push_str(&format!("\n(stopped after {} seconds)", limit.as_secs()));
            }
            if let Err(err) = fs::remove_file(&file) {
                notes.push(format!("its sandbox settings stay on the device: {err}"));
            }
            if let Err(err) = fs::remove_dir_all(&temporary) {
                notes.push(format!("its temporary files stay on the device: {err}"));
            }
            notes.extend(stol_note(&words, code, here));
            // What the system refused is told with the script's own output.
            for note in notes {
                output.push_str(&format!("\n({note})"));
            }
            report(card, id, Outcome::Ran { code, output });
        });
        Ok(())
    }
}

/// The runner where there is no sandbox: it runs nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoRunner;

impl Runner for NoRunner {
    fn start(&mut self, _card: u64, _id: u64, _folder: &Path, _words: &[String]) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "scripts run only inside the sandbox, and thread-flow started without one",
        ))
    }
}
