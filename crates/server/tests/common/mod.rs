// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the test files share: a scratch folder that removes itself, and a
//! bound on every wait.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]
#![allow(
    dead_code,
    reason = "each test file uses its own part of these helpers"
)]

pub mod far;
pub mod tape;

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime};
use thread_flow_ports::ModelHost;
use thread_flow_ports::host::{Model, ToHost, Tool};
use thread_flow_ports::weave::{Fields, Health, Post, Reason, Record, Running, Weave, WeaveError};
use thread_flow_server::log::{Level, Trace};
use thread_flow_server::trace::{TracedHost, Tracer};
use thread_flow_service::fakes::RecordingHost;

/// The longest any test waits for anything.
pub const WAIT: Duration = Duration::from_secs(10);

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder of a test's own under the system's temporary folder, removed
/// when the value is dropped.
#[derive(Debug)]
pub struct Scratch {
    root: PathBuf,
}

impl Scratch {
    /// A new, empty folder. `test` goes into its name, for a person who
    /// finds one left over.
    pub fn new(test: &str) -> Scratch {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.subsec_nanos());
        let root = std::env::temp_dir().join(format!(
            "thread-flow-program-{test}-{}-{nanos}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&root).expect("the scratch folder can be made");
        // The temporary folder is itself behind a link on a Mac, so the
        // tests get the real place.
        let root = fs::canonicalize(&root).expect("the scratch folder has a real place");
        Scratch { root }
    }

    /// The folder's real place.
    pub fn path(&self) -> &Path {
        &self.root
    }

    /// A path inside the folder.
    pub fn join(&self, rest: &str) -> PathBuf {
        self.root.join(rest)
    }

    /// The names in `folder`, sorted.
    pub fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("the folder can be listed")
            .map(|entry| {
                entry
                    .expect("the entry can be read")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A folder that is already gone is what we wanted.
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Runs git in `folder`, and gives what it printed on standard output.
pub fn git(folder: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Writes `text` at `path`, making its folders.
pub fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    fs::write(path, text).expect("the file");
}

/// A repo with `main` checked out, no hooks, and these files committed.
pub fn repo_with(test: &str, files: &[(&str, &str)]) -> (Scratch, PathBuf) {
    let scratch = Scratch::new(test);
    let root = scratch.join("repo");
    fs::create_dir_all(&root).expect("the repo");
    git(&root, &["init", "--quiet", "--initial-branch=main"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["config", "core.hooksPath", "/dev/null"]);
    for (path, text) in files {
        put(&root.join(path), text);
    }
    git(&root, &["add", "--all"]);
    git(
        &root,
        &["commit", "--quiet", "-m", "chore(repo): the first commit"],
    );
    (scratch, root)
}

/// Runs `work` on a thread of its own and gives its answer, or fails the
/// test when it takes longer than [`WAIT`], so nothing hangs the suite.
pub fn within<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, answer) = mpsc::channel();
    thread::spawn(move || {
        // The test stopped waiting when this fails.
        let _ = done.send(work());
    });
    answer
        .recv_timeout(WAIT)
        .unwrap_or_else(|_| panic!("{what} did not finish within {WAIT:?}"))
}

/// What a log wrote, kept where a test can read it.
#[derive(Clone, Default)]
pub struct Kept(pub std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl Kept {
    /// The lines written so far.
    pub fn lines(&self) -> Vec<String> {
        let bytes = self.0.lock().expect("the lock");
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl std::io::Write for Kept {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("the lock").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A writer that takes nothing, as standard error closed.
pub struct Broken;

impl std::io::Write for Broken {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("closed"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::other("closed"))
    }
}

/// The lines a log writes while the test holds it, on this thread alone.
pub struct Captured {
    kept: Kept,
    _guard: tracing::subscriber::DefaultGuard,
}

impl Captured {
    /// The lines written so far.
    pub fn lines(&self) -> Vec<String> {
        self.kept.lines()
    }

    /// The lines written so far, each read as JSON.
    pub fn read(&self) -> Vec<serde_json::Value> {
        self.lines()
            .iter()
            .map(|line| serde_json::from_str(line).expect("every line is one JSON object"))
            .collect()
    }

    /// The last line written.
    pub fn last(&self) -> serde_json::Value {
        self.read().pop().expect("the log wrote a line")
    }
}

/// The program's own log at `most`, with or without the network trace,
/// written to the returned lines until they are dropped.
pub fn capture(
    most: thread_flow_server::log::Level,
    trace: thread_flow_server::log::Trace,
) -> Captured {
    let kept = Kept::default();
    let out = kept.clone();
    let lines = thread_flow_server::log::subscriber(
        most,
        trace,
        move || out.clone(),
        thread_flow_server::log::FileSlot::default(),
    );
    Captured {
        kept,
        _guard: tracing::subscriber::set_default(lines),
    }
}

/// A tracer over a log of `most`, and what the log wrote.
pub fn tracer(most: Level) -> (Tracer, Captured) {
    (Tracer::new(), capture(most, Trace::WithNetwork))
}

/// The run of card 3, as the host takes it.
pub fn run_record(run: &str) -> ToHost {
    ToHost::Run {
        run: run.to_owned(),
        cwd: String::from("/work"),
        system: String::from("THE SYSTEM PROMPT"),
        prompt: String::from("THE PERSON'S WORDS"),
        model: Model {
            provider: String::from("openrouter"),
            model: String::from("some/model"),
        },
        tools: vec![Tool::Read, Tool::Write],
        entries: vec![json!({ "type": "message" })],
    }
}

/// A traced host over a recording one, with a run started on card 3.
pub fn started(most: Level) -> (TracedHost<RecordingHost>, Tracer, Captured, String) {
    let (tracer, kept) = tracer(most);
    let mut host = TracedHost::new(Box::new(RecordingHost::new()), tracer.clone());
    host.send(&run_record("card-3"))
        .expect("the host takes the run");
    let trace = kept.last()["trace"]
        .as_str()
        .expect("a started run has a trace")
        .to_owned();
    (host, tracer, kept, trace)
}

/// Starts the stand-in at `stol` as the supervisor starts `stol`, as `stol
/// --host THREADING` with nothing to read and nowhere to write. With
/// `leads` it leads a process group of its own, as a process the
/// supervisor started does.
pub fn started_as_stol(stol: &Path, threading: &Path, leads: bool) -> StandIn {
    let mut command = Command::new(stol);
    command
        .arg("--host")
        .arg(threading)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    if leads {
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
    }
    StandIn {
        child: command.spawn().expect("the stand-in starts"),
        leads,
    }
}

/// A stand-in process a test started. When the test lets go of it, whether
/// it passed or not, the stand-in and what it started are killed: a test
/// that fails leaves no process behind.
pub struct StandIn {
    child: std::process::Child,
    leads: bool,
}

impl StandIn {
    /// How the stand-in ended, waiting [`ENDS_WITHIN`] at most; nothing
    /// when it still runs then, so a stand-in that nothing stopped fails
    /// its test and does not hang it.
    pub fn ends(&mut self) -> Option<std::process::ExitStatus> {
        let began = std::time::Instant::now();
        loop {
            match self.child.try_wait().expect("the stand-in can be asked") {
                Some(status) => return Some(status),
                None if began.elapsed() >= ENDS_WITHIN => return None,
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
    }
}

/// How long a test waits for a stand-in that something else is to stop.
pub const ENDS_WITHIN: Duration = Duration::from_secs(5);

impl std::ops::Deref for StandIn {
    type Target = std::process::Child;

    fn deref(&self) -> &std::process::Child {
        &self.child
    }
}

impl std::ops::DerefMut for StandIn {
    fn deref_mut(&mut self) -> &mut std::process::Child {
        &mut self.child
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        // It is the test's own child, by its id; one that is gone already
        // is what the test wanted.
        if self.leads {
            let _ = Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{}", self.child.id())])
                .stderr(std::process::Stdio::null())
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What a double of a running weave's health answers.
pub trait AnswersHealth {
    /// The health of the weave at `at`.
    fn health(&self, at: &Running) -> Result<Health, WeaveError>;
}

/// A running weave that serves its health through `T` and no other call:
/// what the supervisor asks of a weave it started.
pub struct HealthOnly<T>(pub T);

impl<T> std::ops::Deref for HealthOnly<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

fn not_served<T>() -> Result<T, WeaveError> {
    Err(WeaveError::new(Reason::Refused, "the double serves health"))
}

impl<T: AnswersHealth + Send + Sync> Weave for HealthOnly<T> {
    fn health(&self, at: &Running) -> Result<Health, WeaveError> {
        self.0.health(at)
    }

    fn weave(&self, _at: &Running) -> Result<Vec<u8>, WeaveError> {
        not_served()
    }

    fn post(&self, _at: &Running, _post: &Post) -> Result<String, WeaveError> {
        not_served()
    }

    fn record(&self, _at: &Running, _id: &str) -> Result<Record, WeaveError> {
        not_served()
    }

    fn patch(&self, _at: &Running, _id: &str, _patch: &Fields) -> Result<Record, WeaveError> {
        not_served()
    }

    fn records(&self, _at: &Running, _state: &str) -> Result<Vec<Record>, WeaveError> {
        not_served()
    }
}

/// Writes `text` as the file `env` of the data folder `data`, open to its own
/// account alone.
#[cfg(unix)]
pub fn env_file(data: &Path, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(data).expect("the data folder");
    let file = data.join("env");
    fs::write(&file, text).expect("the env file is written");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("its mode");
    file
}
