// SPDX-License-Identifier: LicenseRef-Proprietary
//! The supervisor of the `stol` processes Thread Flow starts: one process
//! for each weave it runs, started from that weave's threading and stopped
//! when the server stops (`WEAVE-start`, `WEAVE-stop`, `specs/11-weaves.md`;
//! `design/seams/weaves.md`, "Running a weave"; the org's
//! `runtime-stop-stops-everything`).
//!
//! What the composition root calls:
//!
//! - once, [`Supervisor::new`], with the binary [`crate::stol::built`]
//!   names, the clock, a [`Pause`], and where a token is read;
//! - at its start, before any weave is started, [`Supervisor::stop_left`],
//!   which stops each process an earlier run of the same data folder left
//!   behind and can be shown to be its own ([`crate::leftover`]);
//! - at its start, for each weave it runs, [`Supervisor::run`], which
//!   writes the weave's threading ([`crate::threading`]) and starts its
//!   process, or answers the [`Fault`] the person is to see;
//! - at its stop, [`Supervisor::stop`], which stops every process started
//!   and leaves none ten seconds after it began.
//!
//! No wait here is without an end. A stop counts its time by the steady
//! clock, which does not move while the device sleeps, and by a count of
//! looks; a start counts its time by the clock port and by a count of
//! asks. So a stop gives up after its bound and says what it could not
//! stop, and never waits for ever on a process that will not end.
//!
//! Which weaves Thread Flow runs is the root's to say. Every call blocks
//! its thread, as a call of the weave port does, so the root makes it from
//! a thread that is not one of the runtime's own.
//!
//! The token reaches the process only as the variable the weave names, in
//! the process's environment: it is in no argument, no threading, no fault,
//! and no line of a log (`WEAVE-token`). Nothing here writes to the log.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use thread_flow_ports::weave::{Health, Reason, Running, Weave};
use thread_flow_ports::{Clock, Files};

use crate::leftover;
use crate::registry::Env;
use crate::threading::{self, LISTEN, Run};

/// The longest a started weave has to answer its health (`WEAVE-start`).
pub const ANSWER_WITHIN: Duration = Duration::from_secs(30);

/// The time between two asks of a started weave's health.
pub const ASK_EVERY: Duration = Duration::from_millis(250);

/// The most asks of one started weave's health: twice the asks that fit in
/// [`ANSWER_WITHIN`], so a start ends by its count whatever a clock says.
pub const ASKS_MOST: u32 = 240;

/// How long a process asked to stop has before it is killed. It is half of
/// [`STOP_WITHIN`], so the kill and its wait fit in the other half.
pub const ASK_TO_STOP: Duration = Duration::from_secs(5);

/// No process the supervisor started remains this long after a stop began
/// (`WEAVE-stop`).
pub const STOP_WITHIN: Duration = Duration::from_secs(10);

/// How long a killed process has to be gone before the stop gives up on it
/// and says so: the other half of [`STOP_WITHIN`].
pub const KILL_WITHIN: Duration = Duration::from_secs(5);

/// The time between two looks at processes asked to stop.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// The most looks one wait of a stop takes: twice the looks that fit in
/// [`ASK_TO_STOP`], so a wait ends by its count whatever a clock says, and
/// the steady clock ends it first when the wait between looks is real.
pub const LOOKS_MOST: u32 = 200;

/// Waits while `still` says a process runs: for at most `within` by the
/// steady clock, which does not move while the device sleeps, and for at
/// most [`LOOKS_MOST`] looks, [`LOOK_EVERY`] apart. It answers whether the
/// process still ran at the last look.
fn wait_while(pause: &dyn Pause, within: Duration, mut still: impl FnMut() -> bool) -> bool {
    let began = Instant::now();
    for _look in 0..LOOKS_MOST {
        if !still() {
            return false;
        }
        if began.elapsed() >= within {
            return true;
        }
        pause.pause(LOOK_EVERY);
    }
    still()
}

/// The most bytes kept of the end of what a process wrote to its standard
/// error: what a fault says of a weave that did not start.
pub const SAID_BYTES: usize = 2_000;

/// The longest the end of a stopped process's standard error is waited
/// for, in real time: it is there at once unless something the process
/// started still holds the pipe.
const SAID_WAIT: Duration = Duration::from_secs(1);

/// A wait, beside the clock port: the supervisor waits only through this,
/// so a test with a clock of its own waits for nothing.
pub trait Pause {
    /// Waits `by`.
    fn pause(&self, by: Duration);
}

/// The real wait: the thread sleeps.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sleep;

impl Pause for Sleep {
    fn pause(&self, by: Duration) {
        thread::sleep(by);
    }
}

/// One weave to start: its id, its threading, and where it will answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The weave's id.
    pub id: String,
    /// The weave's threading, a file `stol --host` reads.
    pub threading: PathBuf,
    /// The address the process will answer at, and the name of the
    /// variable its token is in.
    pub running: Running,
}

impl Start {
    /// The start of `run` with the data folder `data`: the threading where
    /// [`threading::write`] puts it, and the loopback address at the run's
    /// port.
    #[must_use]
    pub fn of(data: &Path, run: &Run) -> Start {
        Start {
            id: run.id.clone(),
            threading: threading::path(data, &run.id),
            running: Running::at(
                &format!("http://{LISTEN}:{}", run.port),
                run.token_env.as_deref(),
            ),
        }
    }
}

/// A weave that did not start, for the person to see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// The weave's id.
    pub weave: String,
    /// Why it did not start.
    pub why: Why,
}

/// Why a weave did not start. None holds the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// The supervisor already runs a weave of this id.
    AlreadyStarted,
    /// No `stol` binary is at this place: `cargo xtask stol` fetches it.
    NotBuilt(PathBuf),
    /// The threading was not written, with why.
    NoThreading(String),
    /// The variable the weave names for its token is not set, or is empty.
    NoToken(String),
    /// The system did not start the process, with its words.
    NotStarted(String),
    /// The process was started and could not be noted for a later start to
    /// find (`WEAVE-left`), with why. It was stopped.
    NotNoted(String),
    /// The process ended before it answered: its exit status, or none when
    /// a signal ended it, and the end of what it wrote to standard error.
    Ended {
        /// The exit status.
        code: Option<i32>,
        /// The end of its standard error.
        said: String,
    },
    /// The process did not answer its health within [`ANSWER_WITHIN`] and
    /// was stopped: why the last ask failed, and the end of what the
    /// process wrote to standard error.
    NoAnswer {
        /// The reason of the last ask.
        last: Reason,
        /// The end of its standard error.
        said: String,
    },
    /// The server began to stop before the process answered. The process
    /// is stopped with the others.
    Leaving,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the weave {} did not start: ", self.weave)?;
        match &self.why {
            Why::AlreadyStarted => write!(f, "it is already started"),
            Why::NotBuilt(path) => write!(
                f,
                "no stol binary is at {}; cargo xtask stol fetches it",
                path.display()
            ),
            Why::NoThreading(why) => write!(f, "{why}"),
            Why::NoToken(name) => write!(f, "its token variable {name} is not set, or is empty"),
            Why::NotStarted(why) => write!(f, "the system did not start stol: {why}"),
            Why::NotNoted(why) => write!(
                f,
                "its process could not be noted for a later start, and it was stopped: {why}"
            ),
            Why::Ended {
                code: Some(code),
                said,
            } => write!(f, "stol ended with status {code}: {said}"),
            Why::Ended { code: None, said } => write!(f, "a signal ended stol: {said}"),
            Why::NoAnswer { last, said } => write!(
                f,
                "its health did not answer within {} seconds ({last}), and it was stopped: {said}",
                ANSWER_WITHIN.as_secs()
            ),
            Why::Leaving => write!(f, "Thread Flow began to stop before it answered"),
        }
    }
}

impl std::error::Error for Fault {}

/// The end of what one process wrote to its standard error, kept by a
/// thread of its own so the pipe never fills.
struct Said {
    end: Arc<Mutex<Vec<u8>>>,
    closed: mpsc::Receiver<()>,
}

impl Said {
    /// Reads `pipe` to its end on a thread of its own, keeping the last
    /// [`SAID_BYTES`].
    fn of(pipe: Option<ChildStderr>) -> Said {
        let end = Arc::new(Mutex::new(Vec::new()));
        let (close, closed) = mpsc::channel();
        let kept = Arc::clone(&end);
        thread::spawn(move || {
            let mut pipe = pipe;
            let mut some = [0_u8; 4096];
            while let Some(read) = pipe
                .as_mut()
                .and_then(|pipe| pipe.read(&mut some).ok())
                .filter(|read| *read > 0)
            {
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                kept.extend(some.iter().take(read));
                let over = kept.len().saturating_sub(SAID_BYTES);
                kept.drain(..over);
            }
            // Nobody may be waiting any more, and that is no failure.
            let _nobody_waits = close.send(());
        });
        Said { end, closed }
    }

    /// What the process said last, as text, once it has ended: the pipe's
    /// end is waited for, for at most [`SAID_WAIT`].
    fn text(&self) -> String {
        // The end may not come in time; what was read so far is said.
        let _in_time = self.closed.recv_timeout(SAID_WAIT);
        let end = self.end.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&end).trim().to_owned()
    }
}

/// One process the supervisor started.
struct Started {
    id: String,
    child: Child,
    said: Said,
    /// The weave's threading, beside which the process is noted.
    threading: PathBuf,
}

/// Whether the process has not ended yet.
fn runs(child: &mut Child) -> bool {
    !matches!(child.try_wait(), Ok(Some(_)))
}

/// How a process is sent a signal, beside the clock and the wait: the
/// supervisor signals only through this, so a test can stand in a system
/// that refuses, and see the stop give up.
pub trait Signal {
    /// Sends `signal`, `-TERM` or `-KILL`, to `target`: a process's id, or
    /// with a `-` before it a process group's.
    ///
    /// # Errors
    ///
    /// The system's words when it refused.
    fn send(&self, signal: &str, target: &str) -> Result<(), String>;
}

/// The system's own `kill`. What `kill` itself says goes nowhere: the
/// server's standard error is its log.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kill;

impl Signal for Kill {
    fn send(&self, signal: &str, target: &str) -> Result<(), String> {
        if cfg!(not(unix)) {
            return Err(String::from("this system sends no signal"));
        }
        match Command::new("/bin/kill")
            .args([signal, "--", target])
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(status.to_string()),
            Err(err) => Err(err.to_string()),
        }
    }
}

/// Asks a process to stop, with the signal `stol` ends cleanly on. Adds to
/// `notes` when the system refused.
fn ask(signal: &dyn Signal, one: &Started, notes: &mut Vec<String>) {
    if let Err(why) = signal.send("-TERM", &one.child.id().to_string()) {
        notes.push(format!("the weave {} was not asked to stop: {why}", one.id));
    }
}

/// Kills a process and everything it started: it leads a process group of
/// its own. Adds to `notes` each step the system refused.
fn kill(signal: &dyn Signal, one: &Started, notes: &mut Vec<String>) {
    if let Err(why) = signal.send("-KILL", &format!("-{}", one.child.id())) {
        notes.push(format!(
            "the process group of the weave {} was not killed: {why}",
            one.id
        ));
    }
    if let Err(why) = signal.send("-KILL", &one.child.id().to_string()) {
        notes.push(format!("the weave {} was not killed: {why}", one.id));
    }
}

/// Starts and stops the `stol` processes of the weaves Thread Flow runs.
/// Dropping it stops them too.
pub struct Supervisor {
    stol: PathBuf,
    clock: Box<dyn Clock + Send>,
    pause: Box<dyn Pause + Send>,
    signal: Box<dyn Signal + Send>,
    env: Env,
    names: BTreeMap<String, String>,
    leave: Arc<AtomicBool>,
    started: Vec<Started>,
}

impl Supervisor {
    /// A supervisor that starts the binary at `stol`, tells the time by
    /// `clock`, waits through `pause`, and reads each token through `env`.
    #[must_use]
    pub fn new(
        stol: PathBuf,
        clock: Box<dyn Clock + Send>,
        pause: Box<dyn Pause + Send>,
        env: Env,
    ) -> Supervisor {
        Supervisor {
            stol,
            clock,
            pause,
            signal: Box::new(Kill),
            env,
            names: BTreeMap::new(),
            leave: Arc::new(AtomicBool::new(false)),
            started: Vec::new(),
        }
    }

    /// The same supervisor, handing each process `names` with their values,
    /// in front of what the process inherits (`PROG-env-file`).
    #[must_use]
    pub fn handing(mut self, names: BTreeMap<String, String>) -> Supervisor {
        self.names = names;
        self
    }

    /// The same supervisor, told through `leave` that the server has begun
    /// to stop: a start that still waits for its weave's answer then gives
    /// up at once with [`Why::Leaving`], and its process is stopped with the
    /// others by [`Supervisor::stop`]. So a stop never waits out the thirty
    /// seconds of a start (`WEAVE-stop`).
    #[must_use]
    pub fn leaving(mut self, leave: Arc<AtomicBool>) -> Supervisor {
        self.leave = leave;
        self
    }

    /// The same supervisor, sending each signal through `signal` in place
    /// of the system's own `kill`.
    #[must_use]
    pub fn signalling(mut self, signal: Box<dyn Signal + Send>) -> Supervisor {
        self.signal = signal;
        self
    }

    /// The time since `began`, by the clock; none when the clock went back.
    fn since(&self, began: SystemTime) -> Duration {
        self.clock
            .now()
            .duration_since(began)
            .unwrap_or(Duration::ZERO)
    }

    /// Each weave started and still supervised: its id and its process's
    /// id.
    #[must_use]
    pub fn started(&self) -> Vec<(String, u32)> {
        self.started
            .iter()
            .map(|one| (one.id.clone(), one.child.id()))
            .collect()
    }

    /// Writes the threading of `run` under the data folder `data` through
    /// `files` (`WEAVE-threading`), then starts its process as
    /// [`Supervisor::start`] does. This is what the root calls at its
    /// start, once for each weave it runs.
    ///
    /// # Errors
    ///
    /// The fault the person is to see: the threading was not written, or
    /// the weave did not start. Nothing of the weave runs then.
    pub fn run(
        &mut self,
        files: &mut dyn Files,
        weave: &dyn Weave,
        data: &Path,
        run: &Run,
    ) -> Result<Health, Fault> {
        threading::write(files, data, run).map_err(|err| Fault {
            weave: run.id.clone(),
            why: Why::NoThreading(err.to_string()),
        })?;
        self.start(weave, &Start::of(data, run))
    }

    /// Starts one `stol` process from the threading of `start`, and asks
    /// its health through `weave` every [`ASK_EVERY`] until it answers, for
    /// at most [`ANSWER_WITHIN`] (`WEAVE-start`). The token is read through
    /// the supervisor's `env` and handed to the process only as the
    /// variable the weave names. A call of `weave` that waits long makes
    /// the last ask end that much later, so the root hands in an adapter
    /// with a short wait.
    ///
    /// # Errors
    ///
    /// The fault the person is to see. The process is then not running: it
    /// never started, it ended by itself, or it did not answer in time and
    /// was stopped.
    pub fn start(&mut self, weave: &dyn Weave, start: &Start) -> Result<Health, Fault> {
        let fault = |why| Fault {
            weave: start.id.clone(),
            why,
        };
        if self.started.iter().any(|one| one.id == start.id) {
            return Err(fault(Why::AlreadyStarted));
        }
        if !self.stol.is_file() {
            return Err(fault(Why::NotBuilt(self.stol.clone())));
        }
        let mut command = Command::new(&self.stol);
        command
            .arg("--host")
            .arg(&start.threading)
            .envs(&self.names)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        if let Some(name) = &start.running.token_variable {
            let token = (self.env)(name)
                .filter(|token| !token.is_empty())
                .ok_or_else(|| fault(Why::NoToken(name.clone())))?;
            command.env(name, token);
        }
        // The process leads a group of its own, so a kill takes the
        // commands it started with it.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .spawn()
            .map_err(|err| fault(Why::NotStarted(err.to_string())))?;
        let said = Said::of(child.stderr.take());
        let mut one = Started {
            id: start.id.clone(),
            child,
            said,
            threading: start.threading.clone(),
        };
        // The process is noted before anything waits on it, so a start of
        // this data folder after a crash can find it (`WEAVE-left`). One
        // that has ended already has nothing to note, and its end is the
        // fault, below.
        if let Err(err) = leftover::write(&one.threading, one.child.id())
            && runs(&mut one.child)
        {
            // What the system refused while stopping changes nothing of
            // the fault.
            drop(self.stop_these(std::slice::from_mut(&mut one)));
            return Err(fault(Why::NotNoted(err.to_string())));
        }
        let began = self.clock.now();
        let mut last = Reason::Unreachable;
        for _ask in 0..ASKS_MOST {
            if self.leave.load(Ordering::Relaxed) {
                self.started.push(one);
                return Err(fault(Why::Leaving));
            }
            if let Ok(Some(status)) = one.child.try_wait() {
                leftover::remove(&one.threading);
                return Err(fault(Why::Ended {
                    code: status.code(),
                    said: one.said.text(),
                }));
            }
            last = match weave.health(&start.running) {
                Ok(health) => {
                    self.started.push(one);
                    return Ok(health);
                }
                Err(err) => err.reason(),
            };
            if self.since(began) >= ANSWER_WITHIN {
                break;
            }
            self.pause.pause(ASK_EVERY);
        }
        // The time is up, or the asks are: what the system refused while
        // stopping changes nothing of the fault.
        drop(self.stop_these(std::slice::from_mut(&mut one)));
        Err(fault(Why::NoAnswer {
            last,
            said: one.said.text(),
        }))
    }

    /// Stops each `stol` process an earlier run of the data folder `data`
    /// left behind (`WEAVE-left`): a note under `DATA/weaves/ID/` whose
    /// process still runs and is still the one noted
    /// ([`leftover::is_own`]) is stopped by the steps of
    /// [`Supervisor::stop`], and its note is removed. A note whose process
    /// is gone, or whose id now belongs to another process, stops nothing:
    /// the note is removed and the process is left alone. No process is
    /// looked up by its name. The root calls this before it starts any
    /// weave. It answers each process that could not be stopped, as words;
    /// such a note stays for the next start.
    pub fn stop_left(&self, data: &Path) -> Vec<String> {
        let mut refused = Vec::new();
        for (id, note) in leftover::notes(data) {
            let threading = threading::path(data, &id);
            let own = note.filter(|note| leftover::is_own(note, &threading));
            if let Some(note) = own
                && self.stop_other(&note, &threading)
            {
                refused.push(format!(
                    "the weave {id} an earlier run left behind, process {}, was not stopped",
                    note.pid
                ));
                continue;
            }
            leftover::remove(&threading);
        }
        refused
    }

    /// Stops a process this supervisor did not start itself but that is
    /// shown to be an earlier run's: it is asked to stop, and killed with
    /// its group when it is still that process after [`ASK_TO_STOP`]. Each
    /// look shows again that the id is still that process's, so a signal
    /// never goes to an id the system has given away. It answers whether
    /// the process still runs.
    fn stop_other(&self, note: &leftover::Note, threading: &Path) -> bool {
        let mut still = || leftover::is_own(note, threading);
        // A refusal shows as a process that still runs.
        drop(self.signal.send("-TERM", &note.pid.to_string()));
        if !wait_while(self.pause.as_ref(), ASK_TO_STOP, &mut still) {
            return false;
        }
        drop(self.signal.send("-KILL", &format!("-{}", note.pid)));
        wait_while(self.pause.as_ref(), KILL_WITHIN, &mut still)
    }

    /// Stops every process the supervisor started (`WEAVE-stop`): each is
    /// asked to stop, all at once; one that still runs [`ASK_TO_STOP`]
    /// later is killed with everything it started; and each is waited for,
    /// for [`KILL_WITHIN`] at most, so none remains [`STOP_WITHIN`] after
    /// the stop began. Both waits count by the steady clock and by a count
    /// of looks, so the stop itself always ends: a process that still runs
    /// then is given up on and said. A stopped weave keeps its records in
    /// its data file: nothing here touches it. This is what the root calls
    /// at its stop. It answers each step the system refused and each
    /// process it could not stop, as words; none when all went well.
    pub fn stop(&mut self) -> Vec<String> {
        let mut started = std::mem::take(&mut self.started);
        self.stop_these(&mut started)
    }

    /// Stops the one process started for the weave `id`, as
    /// [`Supervisor::stop`] stops them all, and supervises it no longer: the
    /// person removed the weave, or another weave answered in its place. A
    /// weave that is not started stops nothing.
    pub fn stop_one(&mut self, id: &str) -> Vec<String> {
        let (mut these, rest) = std::mem::take(&mut self.started)
            .into_iter()
            .partition(|one| one.id == id);
        self.started = rest;
        self.stop_these(&mut these)
    }

    /// Stops `started` as [`Supervisor::stop`] says.
    fn stop_these(&self, started: &mut [Started]) -> Vec<String> {
        let mut notes = Vec::new();
        let pause = self.pause.as_ref();
        for one in started.iter() {
            ask(self.signal.as_ref(), one, &mut notes);
        }
        wait_while(pause, ASK_TO_STOP, || {
            started.iter_mut().any(|one| runs(&mut one.child))
        });
        let mut refused = Vec::new();
        for one in started.iter_mut() {
            if runs(&mut one.child) {
                kill(self.signal.as_ref(), one, &mut refused);
            }
        }
        wait_while(pause, KILL_WITHIN, || {
            started.iter_mut().any(|one| runs(&mut one.child))
        });
        let mut still = Vec::new();
        for one in started.iter_mut() {
            if runs(&mut one.child) {
                // The stop gives up on it. Its note stays, so the next
                // start finds it (`WEAVE-left`).
                still.push(format!(
                    "the weave {} was not stopped: its process {} still runs",
                    one.id,
                    one.child.id()
                ));
            } else {
                // The process has ended: nothing is left for a later start
                // to find (`WEAVE-left`).
                leftover::remove(&one.threading);
            }
        }
        // A process that ended by itself before its kill leaves no group
        // to kill, and the system saying so is no refusal: what a kill was
        // refused is said only when a process still runs.
        if !still.is_empty() {
            notes.append(&mut refused);
            notes.append(&mut still);
        }
        notes
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        // A supervisor that goes leaves no process behind it.
        drop(self.stop());
    }
}
