// SPDX-License-Identifier: LicenseRef-Proprietary
//! Which weaves Thread Flow runs, and the keeping of them in step with the
//! registry (`WEAVE-runs`, `WEAVE-runs-start`, `WEAVE-runs-fault`,
//! `WEAVE-runs-same-weave`, `specs/11-weaves.md`; ADR 0021's amendment;
//! `design/seams/weaves.md`, "Running a weave").
//!
//! A weave whose body holds `runs` is one Thread Flow runs. [`wanted`] says
//! which those are, from the registry alone. A [`Runner`] holds the
//! [`Supervisor`] and, at each [`Runner::look`], starts every wanted weave
//! it has not tried and stops every weave it started that is wanted no
//! longer. A weave that does not start stops nothing else: why it did not
//! is kept in the registry, in memory, for the weave's row and its own
//! screen. A weave that starts is checked to be the weave its file holds:
//! the SHA-256 its health answers is the file's, or another process answers
//! at its port, and that is a fault too.
//!
//! Every step here blocks its thread, so the composition root gives the
//! runner a thread of its own with [`start`]: the server's start does not
//! wait for a weave, and a look is asked for with [`Runs::look`]. At the
//! server's stop, [`Runs::stop`] stops every process before it returns
//! (`WEAVE-stop`, the org's `runtime-stop-stops-everything`).

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use thread_flow_ports::Files;
use thread_flow_ports::host::Model;
use thread_flow_ports::weave::{Health, Weave};
use thread_flow_protocol::cut;
use thread_flow_service::resources::{Registry, WeaveSetting};
use thread_flow_service::roles::Role;

use crate::registry::wire_profile;
use crate::supervisor::{AppModel, Supervisor};
use crate::threading::Run;

/// The most bytes of a fault's text the registry is handed
/// (`protocol-bounded-sizes`).
pub const FAULT_BYTES: usize = 2_000;

/// The model this app uses, as a weave's setting takes it
/// (`WEAVE-start-env`): the model of the character a card's run takes, or,
/// with none, `fallback`, the model the program was started with. Its
/// address is its provider's base URL as the program calls it, the first
/// of the provider's address variables `env` holds winning, with no `/` at
/// its end.
#[must_use]
pub fn app_model(
    registry: &Registry,
    fallback: Option<&Model>,
    env: &dyn Fn(&str) -> Option<String>,
) -> AppModel {
    let chosen = registry
        .character_for(Role::Doer)
        .map(|one| (one.provider.as_str(), one.model.as_str()))
        .or_else(|| fallback.map(|one| (one.provider.as_str(), one.model.as_str())));
    let Some((provider, name)) = chosen else {
        return AppModel::None;
    };
    match registry.provider(provider) {
        None => AppModel::None,
        Some(profile) if profile.hosted => AppModel::Hosted,
        Some(profile) => AppModel::OnDevice {
            address: wire_profile(profile, env)
                .base_url
                .trim_end_matches('/')
                .to_owned(),
            name: name.to_owned(),
        },
    }
}

/// The weaves Thread Flow runs, as the registry holds them now: each weave
/// whose body holds `runs`, with its file, its port, its token variable,
/// its settings, and `app`, the model this app uses, when a setting takes
/// it (`WEAVE-runs`, `WEAVE-env`, `WEAVE-start-env`).
#[must_use]
pub fn wanted(registry: &Registry, app: &AppModel) -> Vec<Run> {
    registry
        .weaves()
        .iter()
        .filter_map(|weave| {
            weave.runs.as_ref().map(|runs| Run {
                id: weave.id.clone(),
                weave: PathBuf::from(&runs.file),
                port: runs.port,
                token_env: weave.token_env.clone(),
                settings: weave.settings.clone(),
                model: weave
                    .settings
                    .iter()
                    .any(WeaveSetting::takes_the_model)
                    .then(|| app.clone()),
            })
        })
        .collect()
}

/// The SHA-256 of `bytes`, in lowercase hexadecimal, as a weave's health
/// writes its weave's.
#[must_use]
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            // Writing to a String does not fail.
            let _written = write!(text, "{byte:02x}");
            text
        })
}

/// What the root is told after a look that changed something: each fault
/// and each step of a stop the system refused, as words for the log. The
/// root also tells the screens that a view changed.
pub type Changed = Box<dyn Fn(&[String]) + Send>;

/// Keeps the processes of the weaves Thread Flow runs in step with the
/// registry.
pub struct Runner {
    supervisor: Supervisor,
    files: Box<dyn Files + Send>,
    weave: Box<dyn Weave + Send>,
    data: PathBuf,
    registry: Arc<Mutex<Registry>>,
    changed: Changed,
    leave: Arc<AtomicBool>,
    /// Each weave tried, started or not, as it was wanted then: a weave
    /// that did not start is not tried again until it is wanted anew.
    tried: BTreeMap<String, Run>,
    /// The model the program was started with, for a look when no
    /// character has one.
    fallback: Option<Model>,
}

impl Runner {
    /// A runner over `supervisor` that writes each threading under `data`
    /// through `files`, asks each started weave's health through `weave`,
    /// reads which weaves are wanted from `registry` and keeps each fault
    /// there, and tells `changed` what a look changed.
    #[must_use]
    pub fn new(
        supervisor: Supervisor,
        files: Box<dyn Files + Send>,
        weave: Box<dyn Weave + Send>,
        data: &Path,
        registry: Arc<Mutex<Registry>>,
        changed: Changed,
    ) -> Runner {
        let leave = Arc::new(AtomicBool::new(false));
        Runner {
            supervisor: supervisor.leaving(Arc::clone(&leave)),
            files,
            weave,
            data: data.to_path_buf(),
            registry,
            changed,
            leave,
            tried: BTreeMap::new(),
            fallback: None,
        }
    }

    /// The same runner, taking `model` as the model this app uses when no
    /// character has one ([`app_model`]).
    #[must_use]
    pub fn falling_back_to(mut self, model: Option<Model>) -> Runner {
        self.fallback = model;
        self
    }

    /// Each weave started and still supervised: its id and its process's
    /// id.
    #[must_use]
    pub fn started(&self) -> Vec<(String, u32)> {
        self.supervisor.started()
    }

    /// The flag that tells the runner the server has begun to stop: once it
    /// is set, a look starts nothing, and a start that still waits gives
    /// up. [`start`] hands it to [`Runs::stop`].
    #[must_use]
    pub fn leaving(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.leave)
    }

    fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Brings the processes in step with the registry (`WEAVE-runs-start`):
    /// a weave started or tried that is wanted no longer, or wanted with
    /// another file, port, token variable, settings, or model this app uses
    /// that a setting takes, is stopped and forgotten; a wanted weave not tried yet is started, and why it did not start is
    /// kept in the registry (`WEAVE-runs-fault`). Once the server has begun
    /// to stop, a look starts nothing.
    pub fn look(&mut self) {
        let env = self.supervisor.env();
        let wanted = {
            let registry = self.registry();
            let app = app_model(&registry, self.fallback.as_ref(), &*env);
            wanted(&registry, &app)
        };
        let mut said = Vec::new();
        let gone: Vec<String> = self
            .tried
            .iter()
            .filter(|(_, tried)| !wanted.contains(tried))
            .map(|(id, _)| id.clone())
            .collect();
        let mut changed = !gone.is_empty();
        for id in gone {
            said.extend(self.supervisor.stop_one(&id));
            self.tried.remove(&id);
        }
        for run in wanted {
            if self.leave.load(Ordering::Relaxed) || self.tried.contains_key(&run.id) {
                continue;
            }
            let fault = self.run(&run).map(|fault| cut(&fault, FAULT_BYTES));
            said.extend(fault.clone());
            self.registry().set_weave_fault(&run.id, fault);
            self.tried.insert(run.id.clone(), run);
            changed = true;
        }
        if changed {
            (self.changed)(&said);
        }
    }

    /// Starts one weave, and answers why it did not start, or none.
    fn run(&mut self, run: &Run) -> Option<String> {
        let started =
            self.supervisor
                .run(self.files.as_mut(), self.weave.as_ref(), &self.data, run);
        let health = match started {
            Ok(health) => health,
            Err(fault) => return Some(fault.to_string()),
        };
        let other = self.other_weave(run, &health)?;
        // What the system refused while stopping changes nothing of the
        // fault.
        drop(self.supervisor.stop_one(&run.id));
        Some(format!("the weave {} did not start: {other}", run.id))
    }

    /// Why the weave that answered is not the one `run` names, or none when
    /// it is: the SHA-256 its health answers is the SHA-256 of the weave's
    /// file (`WEAVE-runs-same-weave`).
    fn other_weave(&self, run: &Run, health: &Health) -> Option<String> {
        match self.files.read(&run.weave) {
            Ok(written) if sha256(&written) == health.sha256 => None,
            Ok(_) => Some(String::from("another weave answers at this port")),
            Err(err) => Some(format!(
                "its file {} was not read: {err}",
                run.weave.display()
            )),
        }
    }

    /// Stops each process an earlier run of this data folder left behind
    /// (`WEAVE-left`), and answers each that could not be stopped. [`start`]
    /// calls it before the first look, so before any weave is started.
    pub fn clear(&mut self) -> Vec<String> {
        self.supervisor.stop_left(&self.data)
    }

    /// Stops every process started (`WEAVE-stop`), and answers each step
    /// the system refused.
    pub fn stop(&mut self) -> Vec<String> {
        self.supervisor.stop()
    }
}

/// What the runner's thread is told.
enum Tell {
    /// Look at the registry again.
    Look,
    /// Stop every process and end.
    Stop,
}

/// The runner on its own thread: the way to ask it for a look, and to stop
/// it.
pub struct Runs {
    tell: mpsc::Sender<Tell>,
    leave: Arc<AtomicBool>,
    thread: Mutex<Option<thread::JoinHandle<()>>>,
}

impl Runs {
    /// Asks for a look: the registry may hold another set of weaves to run.
    /// It returns at once; the look happens on the runner's thread.
    pub fn look(&self) {
        // The thread is gone only once the runner has stopped, and then
        // nothing is left to look at.
        let _stopped = self.tell.send(Tell::Look);
    }

    /// Stops every process the runner started, and returns once none
    /// remains (`WEAVE-stop`). A start that still waits for its weave's
    /// answer gives up at once. A second call does nothing.
    pub fn stop(&self) {
        let Some(thread) = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        self.leave.store(true, Ordering::Relaxed);
        let _stopped = self.tell.send(Tell::Stop);
        // A runner that panicked has dropped its supervisor, which stops
        // what it started.
        let _panicked = thread.join();
    }
}

impl Drop for Runs {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Puts `runner` on a thread of its own and asks for its first look, so
/// the caller's start does not wait for a weave (`WEAVE-runs-start`). The
/// thread first stops what an earlier run left behind (`WEAVE-left`).
///
/// # Errors
///
/// When the thread cannot start.
pub fn start(mut runner: Runner) -> std::io::Result<Runs> {
    let (tell, told) = mpsc::channel();
    let leave = runner.leaving();
    let thread = thread::Builder::new()
        .name(String::from("weave-runs"))
        .spawn(move || {
            let left = runner.clear();
            if !left.is_empty() {
                (runner.changed)(&left);
            }
            while let Ok(Tell::Look) = told.recv() {
                runner.look();
            }
            let refused = runner.stop();
            if !refused.is_empty() {
                (runner.changed)(&refused);
            }
        })?;
    let runs = Runs {
        tell,
        leave,
        thread: Mutex::new(Some(thread)),
    };
    runs.look();
    Ok(runs)
}
