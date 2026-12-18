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
//! The process's environment is exactly what a program needs to run on
//! this system ([`thread_flow_system::kept_environment`]), the token, and
//! the weave's own settings, and nothing else of the server's
//! (`WEAVE-start-env`). The token and each secret setting reach the process
//! only as variables in its environment: they are in no argument, no
//! threading, no fault, and no line of a log (`WEAVE-token`, `WEAVE-env`).
//! Nothing here writes to the log.

use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use thread_flow_ports::weave::{Health, Reason, Running, Weave};
use thread_flow_ports::{Clock, Files};
use thread_flow_service::resources::{SettingValue, WeaveSetting};
use thread_flow_system::{Known, Tree};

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

/// The model this app uses, as a weave's setting may take it
/// (`WEAVE-start-env`): on this device, with its address and its name, at
/// a hosted provider, of which nothing is handed to a weave, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppModel {
    /// A model on this device.
    OnDevice {
        /// The base URL of its provider's chat completions, as the program
        /// calls it: the address `/chat/completions` is put after, such as
        /// `http://127.0.0.1:11434/v1`.
        address: String,
        /// The model's name, as the program asks its provider for it.
        name: String,
    },
    /// A model at a hosted provider: its address is of no use without its
    /// key, and a key never reaches a weave this way.
    Hosted,
    /// The app has no model, or its provider is not known.
    None,
}

/// One weave to start: its id, its threading, where it will answer, its
/// settings, and the model this app uses when a setting takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The weave's id.
    pub id: String,
    /// The weave's threading, a file `stol --host` reads.
    pub threading: PathBuf,
    /// The address the process will answer at, and the name of the
    /// variable its token is in.
    pub running: Running,
    /// The weave's settings, which its process is given
    /// (`WEAVE-start-env`).
    pub settings: Vec<WeaveSetting>,
    /// The model this app uses, when one of the settings takes it; none
    /// when none does.
    pub model: Option<AppModel>,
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
            settings: run.settings.clone(),
            model: run.model.clone(),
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
    /// The variable a secret setting takes its value from is not set, or is
    /// empty: the setting's name and the variable's, never a value.
    NoSecret {
        /// The setting's name.
        setting: String,
        /// The variable it takes its value from.
        from: String,
    },
    /// A setting takes the model this app uses, and that model is at a
    /// hosted provider: the setting's name, never a value.
    ModelHosted(String),
    /// A setting takes the app's model, and the app has none: the
    /// setting's name.
    NoModel(String),
    /// The system did not start the process, with its words.
    NotStarted(String),
    /// The process was started and could not be noted for a later start to
    /// find (`WEAVE-left`), with why. It was stopped.
    NotNoted(String),
    /// The process ended before it answered: its exit status, or none when
    /// the system ended it, and the end of what it wrote to standard error.
    Ended {
        /// The exit status.
        code: Option<i32>,
        /// The end of its standard error.
        said: String,
    },
    /// The process ended before it answered, and what it wrote to standard
    /// error names `--stop-with-stdin`, which Thread Flow starts it with: the
    /// release of `stol` pinned in `stol.pin` may predate that option
    /// (`WEAVE-pin`).
    Older {
        /// The tag of the release `stol.pin` names, or the pin's own refusal
        /// when it names none.
        tag: String,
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
            Why::NoSecret { setting, from } => write!(
                f,
                "its setting {setting} takes the secret {from}, which is not set, or is empty"
            ),
            Why::ModelHosted(setting) => write!(
                f,
                "its setting {setting} takes the app's model, which is hosted, not on this device"
            ),
            Why::NoModel(setting) => write!(
                f,
                "its setting {setting} takes the app's model, and the app has none"
            ),
            Why::NotStarted(why) => write!(f, "the system did not start stol: {why}"),
            Why::NotNoted(why) => write!(
                f,
                "its process could not be noted for a later start, and it was stopped: {why}"
            ),
            Why::Ended {
                code: Some(code),
                said,
            } => write!(f, "stol ended with status {code}: {said}"),
            Why::Ended { code: None, said } => write!(f, "the system ended stol: {said}"),
            Why::Older { tag, said } => write!(
                f,
                "stol ended at once: {said}; the stol Thread Flow pins, {tag}, may be older than \
                 Thread Flow needs: it must take --stop-with-stdin, so stol.pin must name a \
                 release that does"
            ),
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
    tree: Tree,
    said: Said,
    /// The weave's threading, beside which the process is noted.
    threading: PathBuf,
}

/// Whether the process has not ended yet.
fn runs(tree: &mut Tree) -> bool {
    !matches!(tree.try_wait(), Ok(Some(_)))
}

/// How a process is asked to stop and ended, beside the clock and the
/// wait: the supervisor reaches the system only through this, so a test
/// can stand in a system that refuses, and see the stop give up.
pub trait Stops {
    /// Asks the process `tree` started to stop cleanly: its standard input
    /// is closed, and `stol --stop-with-stdin` stops as at a request to
    /// terminate (`WEAVE-stop-bound`).
    ///
    /// # Errors
    ///
    /// Why it could not be asked.
    fn ask(&self, tree: &mut Tree) -> io::Result<()>;

    /// Ends `tree` at once, with everything it started.
    ///
    /// # Errors
    ///
    /// The system's words when it refused.
    fn end(&self, tree: &mut Tree) -> io::Result<()>;

    /// Ends `left`, a process an earlier run started as a tree, at once,
    /// with everything it started.
    ///
    /// # Errors
    ///
    /// The system's words when it refused.
    fn end_left(&self, left: &Known) -> io::Result<()>;
}

/// The system's own way to ask and to end (`thread_flow_system`).
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemStops;

impl Stops for SystemStops {
    fn ask(&self, tree: &mut Tree) -> io::Result<()> {
        tree.ask_to_stop()
    }

    fn end(&self, tree: &mut Tree) -> io::Result<()> {
        tree.end()
    }

    fn end_left(&self, left: &Known) -> io::Result<()> {
        left.end()
    }
}

/// Asks a process to stop, as `stol` ends cleanly. Adds to `notes` when it
/// could not be asked.
fn ask(stops: &dyn Stops, one: &mut Started, notes: &mut Vec<String>) {
    if let Err(why) = stops.ask(&mut one.tree) {
        notes.push(format!("the weave {} was not asked to stop: {why}", one.id));
    }
}

/// Ends a process and everything it started. Adds to `notes` when the
/// system refused.
fn end(stops: &dyn Stops, one: &mut Started, notes: &mut Vec<String>) {
    if let Err(why) = stops.end(&mut one.tree) {
        notes.push(format!(
            "the weave {} and what it started were not ended: {why}",
            one.id
        ));
    }
}

/// Starts and stops the `stol` processes of the weaves Thread Flow runs.
/// Dropping it stops them too.
pub struct Supervisor {
    stol: PathBuf,
    clock: Box<dyn Clock + Send>,
    pause: Box<dyn Pause + Send>,
    stops: Box<dyn Stops + Send>,
    env: Env,
    leave: Arc<AtomicBool>,
    started: Vec<Started>,
}

impl Supervisor {
    /// A supervisor that starts the binary at `stol`, tells the time by
    /// `clock`, waits through `pause`, and reads each token and each secret
    /// setting through `env`.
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
            stops: Box::new(SystemStops),
            env,
            leave: Arc::new(AtomicBool::new(false)),
            started: Vec::new(),
        }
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

    /// The same supervisor, asking and ending each process through
    /// `stops` in place of the system's own.
    #[must_use]
    pub fn stopping(mut self, stops: Box<dyn Stops + Send>) -> Supervisor {
        self.stops = stops;
        self
    }

    /// The time since `began`, by the clock; none when the clock went back.
    fn since(&self, began: SystemTime) -> Duration {
        self.clock
            .now()
            .duration_since(began)
            .unwrap_or(Duration::ZERO)
    }

    /// Where the supervisor reads each token and each secret setting: the
    /// server's environment, the file `env`'s names winning.
    #[must_use]
    pub fn env(&self) -> Env {
        Arc::clone(&self.env)
    }

    /// Each weave started and still supervised: its id and its process's
    /// id.
    #[must_use]
    pub fn started(&self) -> Vec<(String, u32)> {
        self.started
            .iter()
            .map(|one| (one.id.clone(), one.tree.id()))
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
    /// at most [`ANSWER_WITHIN`] (`WEAVE-start`). The process's environment
    /// is cleared and then holds only the names this system keeps, with the
    /// values the server has, the weave's settings, which win over a kept
    /// name, and the token (`WEAVE-start-env`). The token and each secret
    /// are read through the supervisor's `env` and handed to the process
    /// only as variables. A setting that takes the model this app uses gets
    /// its address or its name from `start`, and only for a model on this
    /// device. A call of `weave` that waits long makes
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
        // The process holds a pipe from the supervisor as its standard
        // input, and stops when it closes: when it is asked to stop, and
        // when Thread Flow ends however it ends (`WEAVE-stop-bound`).
        let mut command = Command::new(&self.stol);
        command
            .arg("--stop-with-stdin")
            .arg("--host")
            .arg(&start.threading)
            .env_clear()
            .envs(thread_flow_system::kept_environment(&|name| {
                std::env::var_os(name)
            }))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for setting in &start.settings {
            let value = match &setting.value {
                SettingValue::Typed(text) => text.clone(),
                SettingValue::ModelAddress | SettingValue::ModelName => match &start.model {
                    Some(AppModel::OnDevice { address, name }) => {
                        if setting.value == SettingValue::ModelAddress {
                            address.clone()
                        } else {
                            name.clone()
                        }
                    }
                    Some(AppModel::Hosted) => {
                        return Err(fault(Why::ModelHosted(setting.name.clone())));
                    }
                    Some(AppModel::None) | None => {
                        return Err(fault(Why::NoModel(setting.name.clone())));
                    }
                },
                SettingValue::Secret(from) => (self.env)(from)
                    .filter(|secret| !secret.is_empty())
                    .ok_or_else(|| {
                        fault(Why::NoSecret {
                            setting: setting.name.clone(),
                            from: from.clone(),
                        })
                    })?,
            };
            command.env(&setting.name, value);
        }
        if let Some(name) = &start.running.token_variable {
            let token = (self.env)(name)
                .filter(|token| !token.is_empty())
                .ok_or_else(|| fault(Why::NoToken(name.clone())))?;
            command.env(name, token);
        }
        // Started as a tree, so ending it takes the commands it started
        // with it.
        let mut tree =
            Tree::start(command).map_err(|err| fault(Why::NotStarted(err.to_string())))?;
        let said = Said::of(tree.take_errors());
        let mut one = Started {
            id: start.id.clone(),
            tree,
            said,
            threading: start.threading.clone(),
        };
        // The process is noted before anything waits on it, so a start of
        // this data folder after a crash can find it (`WEAVE-left`). One
        // that has ended already has nothing to note, and its end is the
        // fault, below.
        if let Err(err) = leftover::write(&one.threading, one.tree.id())
            && runs(&mut one.tree)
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
            if let Ok(Some(status)) = one.tree.try_wait() {
                leftover::remove(&one.threading);
                let said = one.said.text();
                if said.contains("--stop-with-stdin") {
                    return Err(fault(Why::Older {
                        tag: crate::stol::Pin::of_the_tree()
                            .map_or_else(|refused| refused.to_string(), |pin| pin.id().to_owned()),
                        said,
                    }));
                }
                return Err(fault(Why::Ended {
                    code: status.code(),
                    said,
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
    /// ([`leftover::own`]) is stopped by the steps of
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
            let own = note.filter(|note| leftover::own(note, &threading).is_some());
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
    /// shown to be an earlier run's. It was asked to stop when that run
    /// ended, since its standard input closed with it; it is given
    /// [`ASK_TO_STOP`] to be gone, and ended with all it started when it is
    /// still that process then. Each look shows again that the id is still
    /// that process's, so nothing is ended in the name of an id the system
    /// has given away. It answers whether the process still runs.
    fn stop_other(&self, note: &leftover::Note, threading: &Path) -> bool {
        let mut still = || leftover::own(note, threading).is_some();
        if !wait_while(self.pause.as_ref(), ASK_TO_STOP, &mut still) {
            return false;
        }
        // A refusal shows as a process that still runs.
        if let Some(left) = leftover::own(note, threading) {
            drop(self.stops.end_left(&left));
        }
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
        for one in started.iter_mut() {
            ask(self.stops.as_ref(), one, &mut notes);
        }
        wait_while(pause, ASK_TO_STOP, || {
            started.iter_mut().any(|one| runs(&mut one.tree))
        });
        let mut refused = Vec::new();
        for one in started.iter_mut() {
            if runs(&mut one.tree) {
                end(self.stops.as_ref(), one, &mut refused);
            }
        }
        wait_while(pause, KILL_WITHIN, || {
            started.iter_mut().any(|one| runs(&mut one.tree))
        });
        let mut still = Vec::new();
        for one in started.iter_mut() {
            if runs(&mut one.tree) {
                // The stop gives up on it. Its note stays, so the next
                // start finds it (`WEAVE-left`).
                still.push(format!(
                    "the weave {} was not stopped: its process {} still runs",
                    one.id,
                    one.tree.id()
                ));
            } else {
                // The process has ended: nothing is left for a later start
                // to find (`WEAVE-left`).
                leftover::remove(&one.threading);
            }
        }
        // A process that ended by itself before it was ended leaves nothing
        // to end, and the system saying so is no refusal: what an end was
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
