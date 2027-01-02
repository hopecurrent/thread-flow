// SPDX-License-Identifier: LicenseRef-Proprietary
//! The composition root: the one place that builds the parts and hands each
//! its ports (the spec's `design-one-composition-root`). One thread owns the
//! core and takes every event in turn, so the store has one writer; it runs
//! under supervision, and its alarms are armed on tokio's timers
//! ([`crate::actor`]).

use crate::actor::{Message, Timers};
use crate::args::{self, Asked, Options};
use crate::disk::DiskFiles;
use crate::env_file::{EnvFile, no_key};
use crate::folder::GitFolders;
use crate::http::{self, Protocol, Seen, Sent};
use crate::inner::ours::Ours;
use crate::log::{CORE, FileSlot, LOG_FOLDER, Level, NETWORK, PROGRAM, PROTOCOL, Trace, daily};
use crate::model_door::ModelDoor;
use crate::model_host::InProcessHost;
use crate::notify::LogNotify;
use crate::registry::keyed;
use crate::runner::{self, NoRunner, ScriptRunner};
use crate::sandbox;
use crate::source::FolderSource;
use crate::strands::{Key, Strands};
use crate::tapes::Recorder;
use crate::trace::{TracedHost, TracedRunner, TracedSource, Tracer, wrote};
use crate::weave::HttpWeave;
use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, SystemTime};
use thread_flow_inference::{Recording, Wire};
use thread_flow_persistence::knowledge_index::SqliteKnowledgeIndex;
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::host::{Model, Tool};
use thread_flow_ports::knowledge::Knowledge as _;
use thread_flow_ports::{Clock, Files, Notify, Runner, Source};
use thread_flow_protocol::{Fault, Intent, View, ViewRef};
use thread_flow_service::core::{Core, Event, Ports, Settings};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{CharacterSpec, Registry};
use thread_flow_service::tape::{Start, TapeDeck, TapedSettings, TapedWeave};
use thread_flow_system::{Heard, find_program, make_private_folder};
use tokio::sync::{broadcast, watch};
use tracing::Subscriber;
use tracing_subscriber::fmt::MakeWriter;

/// The store's file name, in the data folder.
pub const STORE: &str = "thread-flow.sqlite";

/// The knowledge index's file, in the data folder's `knowledge` folder
/// (`KB-start`).
pub const KNOWLEDGE_INDEX: &str = "knowledge/index.sqlite";

/// The file that holds the protocol's token when the program made its own,
/// in the data folder, readable by the person's account alone.
pub const TOKEN_FILE: &str = "protocol.token";

/// A fresh token: 32 bytes from the system's randomness, in hex.
///
/// # Errors
///
/// A line for the person when the system gives no randomness.
pub fn new_token() -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|err| format!("the system gave no randomness: {err}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Writes the token where only the person's account reads it.
///
/// # Errors
///
/// When the device refuses.
pub fn keep_token(file: &std::path::Path, token: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    // Made afresh each start, so an older file's wider rights do not stay.
    match std::fs::remove_file(file) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    let mut kept = thread_flow_system::make_private_file(file)?;
    kept.write_all(token.as_bytes())?;
    kept.sync_all()
}

/// The exit status for a command line that cannot be read.
pub const BAD_COMMAND_LINE: u8 = 2;

/// The exit status when the program cannot start.
pub const CANNOT_START: u8 = 3;

/// The longest one ask of a started weave's health waits: short, so the
/// last ask of a start that is told to leave ends soon (`WEAVE-stop`).
const HEALTH_WAIT: Duration = Duration::from_secs(1);

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn offset(&self, at: SystemTime) -> i32 {
        thread_flow_system::local_offset(at)
    }
}

/// Where the protocol's token comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenFrom {
    /// The shell that started the program chose it.
    Shell,
    /// The program makes one and keeps it in the data folder.
    Made,
}

impl TokenFrom {
    /// The word for it in the log.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            TokenFrom::Shell => "shell",
            TokenFrom::Made => "made",
        }
    }
}

/// How a card's local scripts run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scripts {
    /// Inside the sandbox runtime.
    Sandboxed {
        /// The sandbox runtime's entry file.
        runtime: std::path::PathBuf,
    },
    /// Not at all: with no sandbox, a script is refused.
    Refused,
}

impl Scripts {
    /// The word for it in the log.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Scripts::Sandboxed { .. } => "sandboxed",
            Scripts::Refused => "refused",
        }
    }
}

/// Every choice the command line makes about how the program runs, in one
/// place, so each combination of options can be tested without starting
/// anything. The composition root follows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Where the protocol's token comes from.
    pub token: TokenFrom,
    /// How a card's local scripts run.
    pub scripts: Scripts,
    /// The model characters use: none when none is set, and then no character runs.
    pub model: Option<thread_flow_ports::host::Model>,
    /// How much the log says.
    pub log: Level,
    /// Whether the log holds network accesses.
    pub trace: Trace,
}

/// The plan the options make.
#[must_use]
pub fn plan(options: &Options) -> Plan {
    Plan {
        model: options.model.clone(),
        token: if options.token.is_some() {
            TokenFrom::Shell
        } else {
            TokenFrom::Made
        },
        scripts: match &options.sandbox {
            Some(runtime) => Scripts::Sandboxed {
                runtime: runtime.clone(),
            },
            None => Scripts::Refused,
        },
        log: options.log,
        trace: if options.network {
            Trace::WithNetwork
        } else {
            Trace::Events
        },
    }
}

/// The model a run uses: the one the options name, else the one the data
/// folder's env file names under `THREAD_FLOW_MODEL`, else the one the
/// person's default character runs on. The shell starts from the desktop,
/// whose environment may hold no name at all, and the file beside the keys
/// is where a person names a model (`PROG-env`, `PROG-env-file`), so a core
/// the shell starts without a name in its options still has the model the
/// workspace runs (`CHAR-model`, `C-ai-optional`).
///
/// # Errors
///
/// Words for a name in the file that is not `PROVIDER/MODEL`.
pub fn model_for_the_run(
    named: Option<&Model>,
    env: &dyn Fn(&str) -> Option<String>,
    character: Option<&CharacterSpec>,
) -> Result<Option<Model>, String> {
    if let Some(model) = named {
        return Ok(Some(model.clone()));
    }
    if let Some(name) = env("THREAD_FLOW_MODEL").filter(|name| !name.is_empty()) {
        return crate::args::model(&name).map(Some);
    }
    Ok(character.map(|one| Model {
        provider: one.provider.clone(),
        model: one.model.clone(),
    }))
}

/// The log's subscriber a plan asks for, writing to `out` and to `file`.
pub fn subscriber_of<W>(plan: &Plan, out: W, file: FileSlot) -> impl Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    crate::log::subscriber(plan.log, plan.trace, out, file)
}

/// The least a card maker's run needs beside its conversation: its own
/// instructions, its eight tool schemas, and room for its answer
/// (`DOOR-context`). The character's own words and the open cards are not
/// counted, so a run may need more; a model that reads less than this can
/// answer nothing.
#[must_use]
pub fn card_maker_needs() -> u64 {
    let tools = [
        Tool::Draft,
        Tool::Parts,
        Tool::Ask,
        Tool::Ready,
        Tool::Read,
        Tool::Ls,
        Tool::Find,
        Tool::Grep,
    ];
    let schemas = serde_json::to_string(&crate::inner::steps::defs(&tools)).unwrap_or_default();
    let instructions = thread_flow_service::context::DRAFT_RULES;
    u64::try_from(
        (instructions.len() + schemas.len())
            .div_ceil(thread_flow_service::context::BYTES_PER_TOKEN),
    )
    .unwrap_or(u64::MAX)
    .saturating_add(thread_flow_service::context::ANSWER_TOKENS)
}

/// A fault as the log says it: one `fault` event, an error, with where and
/// on which card, and its words, which a person or a model may have
/// written, only in a verbose log.
pub fn log_fault(fault: &Fault) {
    Tracer::new().fault(fault);
}

/// What the protocol saw, as the log says it. A request served is a
/// network access; a stream that opens or closes is the protocol's own.
pub fn log_seen(seen: &Seen) {
    match seen {
        Seen::Opened { screen, open } => {
            let (screen, open) = (screen.as_deref(), *open as u64);
            wrote!(info, target: PROTOCOL, event = "protocol.stream.opened", screen, open);
        }
        Seen::Closed { screen, open } => {
            let (screen, open) = (screen.as_deref(), *open as u64);
            wrote!(info, target: PROTOCOL, event = "protocol.stream.closed", screen, open);
        }
        Seen::Full => wrote!(warn, target: PROTOCOL, event = "protocol.stream.refused"),
        Seen::Served {
            method,
            path,
            status,
            ms,
        } => wrote!(info,
            target: NETWORK,
            event = "net.request.served",
            http.request.method = method.as_str(),
            url.path = path.as_str(),
            http.response.status_code = status,
            ms,
        ),
    }
}

/// One sentence of the program's own, as a `note`.
pub(crate) fn note(level: Level, text: &str) {
    match level {
        Level::Error => wrote!(error, target: PROGRAM, event = "note", text),
        Level::Warn => wrote!(warn, target: PROGRAM, event = "note", text),
        Level::Info => wrote!(info, target: PROGRAM, event = "note", text),
        Level::Verbose => wrote!(debug, target: PROGRAM, event = "note", text),
    }
}

/// What stops with the program.
struct Running {
    events: mpsc::Sender<Message>,
    host: InProcessHost,
    /// Routes each event to the strand of its card and hands it the core.
    dispatcher: thread::JoinHandle<()>,
    /// The outside's poller: the flag that stops it and its thread.
    poll: Option<(Arc<AtomicBool>, thread::JoinHandle<()>)>,
    /// The loop that reads each waiting card's record (`WEAVE-ask-again`).
    asking: Option<crate::asking::Stop>,
    /// The weaves Thread Flow runs, on their own thread (`WEAVE-runs-start`).
    weaves: Option<Arc<crate::weave_runs::Runs>>,
    token: String,
    registry: Arc<Mutex<Registry>>,
    knowledge: Arc<Mutex<SqliteKnowledgeIndex>>,
    indexed: watch::Receiver<Option<Result<Indexed, String>>>,
}

/// What the start's index run of the built-in base did, as its log line
/// says (`KB-start`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indexed {
    /// The folders the base covers.
    pub folders: usize,
    /// The folders the run indexed again, their revision having changed.
    pub rebuilt: usize,
    /// The passages the index holds for the base after the run.
    pub passages: u64,
}

/// The core, running in this process: its door, intents in and views out
/// (`CORE-door`). A wrapper carries it over whatever transport fits: the
/// hub over HTTP, the desktop shell over Tauri's commands. The door knows
/// neither (`CORE-transport`).
pub struct Door {
    events: mpsc::Sender<Message>,
    views: broadcast::Sender<Sent>,
    host: InProcessHost,
    dispatcher: Mutex<Option<thread::JoinHandle<()>>>,
    /// Stops the outside's poller when the door closes.
    poll: Option<(Arc<AtomicBool>, thread::JoinHandle<()>)>,
    /// Stops the loop that reads waiting cards' records when the door
    /// closes.
    asking: Option<crate::asking::Stop>,
    /// Stops the weaves Thread Flow runs when the door closes
    /// (`WEAVE-stop`).
    weaves: Option<Arc<crate::weave_runs::Runs>>,
    token: String,
    /// The registry the core and the program share.
    registry: Arc<Mutex<Registry>>,
    /// The knowledge index, read through the registry's coverage.
    knowledge: Arc<Mutex<SqliteKnowledgeIndex>>,
    /// Holds the start's index run once it ends.
    indexed: watch::Receiver<Option<Result<Indexed, String>>>,
    handle: tokio::runtime::Handle,
    runtime: Mutex<Option<tokio::runtime::Runtime>>,
}

impl Door {
    /// Hands `intent` to the core, from `screen` when one sent it. False
    /// when the core is no longer there.
    pub fn send(&self, intent: Intent, screen: Option<String>) -> bool {
        self.events
            .send(Message::Event(Event::Intent(intent), screen))
            .is_ok()
    }

    /// A new reader of the views going up, from now on.
    #[must_use]
    pub fn views(&self) -> broadcast::Receiver<Sent> {
        self.views.subscribe()
    }

    /// The runtime the core's runs, alarms and strands are on, for a
    /// wrapper's own tasks beside them.
    #[must_use]
    pub fn runtime(&self) -> &tokio::runtime::Handle {
        &self.handle
    }

    /// The registry the core and the program share, built-ins with the
    /// person's.
    #[must_use]
    pub fn registry(&self) -> Arc<Mutex<Registry>> {
        Arc::clone(&self.registry)
    }

    /// The knowledge index the start opened, over the registry's coverage
    /// (`KB-start`).
    #[must_use]
    pub fn knowledge(&self) -> Arc<Mutex<SqliteKnowledgeIndex>> {
        Arc::clone(&self.knowledge)
    }

    /// Waits for the start's index run of the built-in base to end, and
    /// answers what it did, or why it failed (`KB-start`).
    ///
    /// # Errors
    ///
    /// The run's reason when it failed, and words for a run that stopped
    /// with the runtime before it ended.
    pub fn indexed(&self) -> Result<Indexed, String> {
        let mut indexed = self.indexed.clone();
        let ended = self
            .handle
            .block_on(indexed.wait_for(Option::is_some))
            .map(|ended| ended.clone());
        match ended {
            Ok(Some(ran)) => ran,
            Ok(None) | Err(_) => Err(String::from("the start's index run did not end")),
        }
    }

    /// The protocol's token, for a wrapper that puts a door on a listener.
    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Stops every `stol` process the server started, and returns once none
    /// remains: none remains ten seconds after this began (`WEAVE-stop`,
    /// `runtime-stop-stops-everything`). The server calls it when it is
    /// told to stop, before its listener has let every open screen go, and
    /// [`Door::close`] calls it again. A second call does nothing.
    pub fn leave(&self) {
        if let Some(weaves) = &self.weaves {
            weaves.stop();
        }
    }

    /// Stops the core: its runs, its dispatcher, then its runtime. A second
    /// call does nothing.
    pub fn close(&self) {
        let Some(dispatcher) = self
            .dispatcher
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        if let Some((stop, poll)) = &self.poll {
            stop.store(true, Ordering::Relaxed);
            poll.thread().unpark();
        }
        if let Some(asking) = &self.asking {
            asking.stop();
        }
        self.host.close();
        if self.events.send(Message::Stop).is_err() {
            note(Level::Warn, "the core had stopped before the program did");
        }
        if dispatcher.join().is_err() {
            note(Level::Error, "the core's dispatcher panicked");
        }
        // The dispatcher has ended, so no Settings operation starts another
        // weave.
        self.leave();
        if let Some(runtime) = self
            .runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            // Not dropped in place: a close from inside one of its own
            // tasks would otherwise panic.
            runtime.shutdown_background();
        }
        wrote!(info, target: PROGRAM, event = "program.stopped");
    }
}

/// The lines of the card maker's path on one `Say` intent, once the core has
/// handled it (`cardmaker.trace`, at warn so they show in a run at info): what
/// the core answered, then every value `start_card_maker` decides on, so a run
/// refused before its first model call shows the check that refused it.
fn card_maker_said(
    core: &Core,
    shown: &[View],
    faults: usize,
    said: &Option<(Option<u64>, usize, String)>,
) {
    let Some((card, _, _)) = said else {
        return;
    };
    let made = shown.iter().find_map(|view| match view {
        View::Go {
            view: ViewRef::Card { number },
        } => Some(*number),
        View::Card(one) => Some(one.number),
        _ => None,
    });
    let refused = shown.iter().find_map(|view| match view {
        View::Failed(err) => Some(format!("{:?}: {}", err.error, err.text)),
        _ => None,
    });
    let card = made.or(*card);
    wrote!(warn,
        target: CORE,
        event = "cardmaker.trace",
        step = "intent.say.handled",
        card = card,
        views = shown.len(),
        faults = faults,
        refused = refused.as_deref(),
    );
    let Some(card) = card else {
        return;
    };
    // A reading of what the start would see: no run is sent, nothing changes.
    let trace = core.card_maker_trace(card);
    wrote!(warn,
        target: CORE,
        event = "cardmaker.trace",
        step = "role_character",
        card = trace.card,
        role = trace.role,
        assigned = trace.role_assigned.as_deref(),
        character = trace.role_character.as_deref(),
        character_enabled = trace.role_character_enabled,
        characters = trace.characters,
        characters_enabled = trace.characters_enabled,
    );
    wrote!(warn,
        target: CORE,
        event = "cardmaker.trace",
        step = "role_model",
        card = trace.card,
        role = trace.role,
        role_model = trace.role_model.as_deref(),
        settings_model = trace.settings_model.as_deref(),
        is_none = trace.role_model.is_none(),
    );
    wrote!(warn,
        target: CORE,
        event = "cardmaker.trace",
        step = "start_card_maker.gates",
        card = trace.card,
        card_known = trace.card_known,
        drafting_already = trace.drafting_already,
        drafting_count = trace.drafting_count,
        drafts_most = trace.drafts_most,
        source_open = "not-probed",
        refusal = trace.refusal.as_deref(),
    );
    let entries = match &trace.entries {
        Ok(count) => count.to_string(),
        Err(why) => format!("error: {why}"),
    };
    let first = match &trace.first_weave {
        Ok(Some(weave)) => weave.clone(),
        Ok(None) => String::from("none"),
        Err(why) => format!("error: {why}"),
    };
    wrote!(warn,
        target: CORE,
        event = "cardmaker.trace",
        step = "start_card_maker.reads",
        card = trace.card,
        entries = entries.as_str(),
        first_weave = first.as_str(),
        draft_system_bytes = trace.draft_system_bytes,
    );
}

/// Builds every part and starts the core in this process, behind its door.
///
/// # Errors
///
/// A line for the person when a part cannot start.
pub fn open(options: &Options, file: &FileSlot) -> Result<Door, String> {
    open_with(options, file, Box::new(LogNotify::new()))
}

/// The same, with the wrapper's own notification adapter: the desktop shell
/// shows one on its device, and the hub writes its own log.
pub fn open_with(
    options: &Options,
    file: &FileSlot,
    notify: Box<dyn Notify + Send>,
) -> Result<Door, String> {
    let (views, _) = broadcast::channel(http::VIEWS_KEPT);
    // The runtime comes first: the core's alarms are armed on its timers.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|err| format!("the core's runtime could not start: {err}"))?;
    let handle = runtime.handle().clone();
    let running = compose(options, views.clone(), file, handle.clone(), notify)?;
    Ok(Door {
        events: running.events,
        views,
        host: running.host,
        dispatcher: Mutex::new(Some(running.dispatcher)),
        poll: running.poll,
        asking: running.asking,
        weaves: running.weaves,
        token: running.token,
        registry: running.registry,
        knowledge: running.knowledge,
        indexed: running.indexed,
        handle,
        runtime: Mutex::new(Some(runtime)),
    })
}

/// Builds every part and starts the core's dispatcher.
fn compose(
    options: &Options,
    views: broadcast::Sender<Sent>,
    file: &FileSlot,
    runtime: tokio::runtime::Handle,
    notify: Box<dyn Notify + Send>,
) -> Result<Running, String> {
    let mut files = DiskFiles;
    let made = |what: &str, err: std::io::Error| format!("{what}: {err}");
    // A data folder the program makes is open to this account alone from
    // the start, so what is written in it later, such as the `env` file,
    // is too (`PROG-env-file`). One that is there is the person's own.
    if !options.data.exists() {
        make_private_folder(&options.data).map_err(|err| made("the data folder", err))?;
    }
    let data = files
        .resolve(&options.data)
        .map_err(|err| made("the data folder", err))?;
    let data_folder = data.clone();
    let env_file = EnvFile::read(&data)?;
    let env = env_file.before(Arc::new(|name| std::env::var(name).ok()));
    let plan = plan(options);
    let tracer = Tracer::new();
    let client = reqwest::Client::builder()
        .build()
        .map_err(|err| format!("the HTTP client: {err}"))?;
    let kept = daily(&data.join(LOG_FOLDER)).map_err(|err| made("the log's folder", err))?;
    file.fill(Box::new(kept));
    wrote!(info,
        target: PROGRAM,
        event = "program.started",
        version = env!("CARGO_PKG_VERSION"),
        log = plan.log.word(),
        trace = plan.trace.word(),
        token = plan.token.word(),
        scripts = plan.scripts.word(),
        model = plan.model.as_ref().map(crate::trace::model_name).as_deref(),
    );
    let folder = options.folder.clone().unwrap_or_else(|| data.join("work"));
    std::fs::create_dir_all(&folder).map_err(|err| made("the working folder", err))?;
    let folder = files
        .resolve(&folder)
        .map_err(|err| made("the working folder", err))?;
    // Opened here once so a store that cannot open stops the start; the
    // core's thread opens its own, since a store stays on one thread. The
    // model table comes from here: the store keeps it, and a store with none
    // takes the rule of thumb's first fill. A run's
    // model stays the character's, so the table answers the calls that are not runs.
    let mut opened = SqliteStore::open(&data.join(STORE)).map_err(|err| made("the store", err))?;
    if let Some(migrated) = opened.migrated() {
        told_migrated(migrated);
    }
    let mut registry = crate::registry::load(&opened)?;
    // The core is handed the model the options name, else the one the data
    // folder's env file names, else the one the person's default character
    // runs on, so the card maker's role always has a model the workspace
    // runs (`CHAR-model`, `C-ai-optional`).
    let run_model = model_for_the_run(
        plan.model.as_ref(),
        env.as_ref(),
        registry.default_character(),
    )?;
    crate::registry::seed(
        &mut opened,
        &mut registry,
        run_model.as_ref(),
        &options.character,
        SystemTime::now(),
    )?;
    crate::registry::ship_own_words(&mut registry, &data)?;
    // The design-loop weave's place: the folder a person opens that holds the
    // weave, named by `THREAD_FLOW_DESIGN_LOOP`. When that is unset, the
    // weave's own repository under the data folder, `DATA/weaves/design-loop`,
    // where the app keeps the clone (`WEAVE-builtin`).
    let design_loop = std::env::var_os("THREAD_FLOW_DESIGN_LOOP").map_or_else(
        || crate::design_loop::folder(&data),
        std::path::PathBuf::from,
    );
    crate::registry::ship_design_loop_at(&mut registry, &data, &design_loop)?;
    let registry = Arc::new(Mutex::new(registry));
    // The index is opened here, so one that cannot open stops the start, and
    // filled once the start is done: it waits for no index run (`KB-start`).
    let coverage = crate::registry::coverage(Arc::clone(&registry))
        .map_err(|err| made("the knowledge index's coverage", err))?;
    let knowledge = Arc::new(Mutex::new(
        SqliteKnowledgeIndex::open(&data.join(KNOWLEDGE_INDEX))
            .map_err(|err| made("the knowledge index", err))?
            .with_coverage(coverage),
    ));
    let offered = crate::models::offered(run_model.as_ref(), env.as_ref())?;
    // The prices come from a catalog the store keeps, read again when it is
    // stale: a price is a list price, and the reply's own bill always wins. A
    // read that fails leaves the last catalog.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    // A table with no row the catalog prices reads none, so a program of
    // models on the device starts with no network.
    let wanted = crate::models::needs_catalog(&crate::models::unpriced(&opened, &offered)?);
    let kept_catalog = if wanted {
        crate::models::kept_catalog(&opened)?
    } else {
        None
    };
    let catalog = match kept_catalog {
        _ if !wanted => None,
        Some(catalog) if !crate::models::stale(&catalog, now) => Some(catalog),
        _ => {
            let read = crate::models::read(
                &client,
                runtime.clone(),
                &tracer,
                &now.to_string(),
                thread_flow_inference::catalog::OPENROUTER,
            );
            match read {
                Some(catalog) => {
                    crate::models::keep_catalog(&mut opened, &catalog)?;
                    Some(catalog)
                }
                None => kept_catalog,
            }
        }
    };
    // The table's `run` row says which model does a card's work, and the
    // character takes it from there.
    crate::models::load(&mut opened, &offered, catalog.as_ref())?;
    drop(opened);
    // A model that cannot run says so at the start, before a card finds out.
    if let Some(model) = &run_model {
        let registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
        let why = registry.provider(&model.provider).map_or_else(
            || {
                Some(format!(
                    "thread-flow knows no provider named {}",
                    model.provider
                ))
            },
            |profile| {
                if !profile.enabled {
                    return Some(format!("the provider {} is disabled", profile.id));
                }
                if keyed(profile, env.as_ref()) {
                    return None;
                }
                // The file's name alone: the data folder's path names the
                // person.
                let name = profile.key_env.first()?;
                Some(no_key(&profile.id, name, "the file env in the data folder"))
            },
        );
        if let Some(why) = why {
            let model = crate::trace::model_name(model);
            wrote!(warn, target: PROGRAM, event = "model.unready", model = model.as_str(), why = why.as_str());
        }
    }
    files
        .append(&data.join(thread_flow_service::sessions::AUDIT), b"")
        .map_err(|err| made("the audit file", err))?;

    let token = match (plan.token, &options.token) {
        (TokenFrom::Shell, Some(token)) => token.clone(),
        _ => {
            let token = new_token()?;
            keep_token(&data_folder.join(TOKEN_FILE), &token)
                .map_err(|err| made("the token's file", err))?;
            // The file's name alone: the data folder's path names the person.
            wrote!(info, target: PROTOCOL, event = "protocol.token.kept", token_file = TOKEN_FILE);
            token
        }
    };
    let (events, inbox) = mpsc::channel::<Message>();
    let tell = events.clone();
    // The model boundary is recorded when `--record-context DIR` names a
    // folder: the transport the model door sends through keeps each request
    // and its answer, whole, in one file for this run (`RECORD-flag`). Off
    // by default, and never a line in the log (`RECORD-not-log`).
    let recording = match &options.record_context {
        Some(folder) => Some(Arc::new(
            crate::recording::Recorder::begin(folder).map_err(|err| made("the recording", err))?,
        )),
        None => None,
    };
    let door = {
        let tracer = tracer.clone();
        let transport = crate::inference::Over::heard_by(
            client.clone(),
            Arc::new(move |run: &str, sent| tracer.sent(run, &sent)),
        );
        let wire: Arc<dyn Wire> = match &recording {
            Some(recorder) => Arc::new(Recording::new(Arc::new(transport), recorder.sink())),
            None => Arc::new(transport),
        };
        let reach = crate::model_door::registered(
            Arc::clone(&registry),
            wire,
            Arc::clone(&env),
            env_file.path().to_path_buf(),
        );
        ModelDoor::new(reach, Arc::new(SystemTime::now))
            .reading(crate::model_door::loaded_context(
                Arc::clone(&registry),
                client.clone(),
                Arc::clone(&env),
            ))
            .declaring(crate::model_door::declared_context(
                Arc::clone(&registry),
                client.clone(),
                Arc::clone(&env),
            ))
    };
    // A model on the device loads before the person's first request, not
    // inside it; the window does not wait for it (`DOOR-warm`).
    if let Some(model) = run_model.as_ref().filter(|model| {
        registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .provider(&model.provider)
            .is_some_and(|profile| !profile.hosted && profile.enabled)
    }) {
        let door = door.clone();
        let model = model.clone();
        runtime.spawn(async move {
            let started = std::time::Instant::now();
            let warmed = door.warm(&model).await;
            let named = crate::trace::model_name(&model);
            let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            match warmed {
                Ok(()) => {
                    wrote!(info, target: PROGRAM, event = "model.warmed", model = named.as_str(), ms = ms);
                }
                Err(why) => {
                    let why = why.to_string();
                    wrote!(warn, target: PROGRAM, event = "model.warm.failed", model = named.as_str(), ms = ms, why = why.as_str());
                }
            }
            // Once, before the person's first sentence: a model the host runs
            // with less context than a card maker's run needs can answer
            // nothing, and the app says so by name instead of leaving every
            // sentence to be refused (`DOOR-context`).
            if let Err(why) = door.fits(&model, card_maker_needs()).await {
                wrote!(warn, target: PROGRAM, event = "model.context.small", model = named.as_str(), why = why.as_str());
            }
        });
    }
    let host = InProcessHost::start(
        runtime.clone(),
        Arc::new(Ours::new(door)),
        Arc::new(move |record| {
            // The core's thread is gone only when the program is stopping,
            // and then what a run says has no reader.
            let sent = tell.send(Message::Event(Event::Host(record), None)).is_ok();
            if !sent {
                note(Level::Verbose, "a run spoke after the core stopped");
            }
            sent
        }),
    )
    // A weave a character proposes is checked by the same `stol` the
    // supervisor runs (`WEAVE-propose-check`).
    .with_stol(crate::weave_check::KeptStol::of(&data));
    let link = host.clone();
    let mut script_reads = Vec::new();
    for read in &options.script_reads {
        script_reads.push(
            files
                .resolve(read)
                .map_err(|err| made("a folder scripts may read", err))?,
        );
    }
    // The cards work in the working folder itself; keeping a card's work
    // apart is the person's choice of folder, not thread-flow's.
    let cards_source: Box<dyn Source + Send> = Box::new(FolderSource::new(folder.clone()));
    let cards_runner: Box<dyn Runner + Send> = match &plan.scripts {
        Scripts::Sandboxed { runtime } => {
            let path_var = std::env::var_os("PATH").unwrap_or_default();
            let node = find_program(&options.node, &path_var, &|path| path.is_file()).ok_or_else(
                || format!("the Node program {:?} is not on this device", options.node),
            )?;
            let node = files
                .resolve(&node)
                .map_err(|err| made("the Node program", err))?;
            let runtime = files
                .resolve(runtime)
                .map_err(|err| made("the sandbox runtime", err))?;
            files
                .size(&runtime)
                .map_err(|err| made("the sandbox runtime", err))?;
            script_reads
                .extend(sandbox::prefix_of(&node).filter(|prefix| prefix.parent().is_some()));
            script_reads.extend(sandbox::package_of(&runtime));
            // The runtime starts a shell by name from PATH. A shell on PATH
            // may be a symlink into another prefix, so the sandbox reads
            // both the name's folder and the program's.
            let shell = ["bash", "sh"]
                .iter()
                .find_map(|name| find_program(name, &path_var, &|path| path.is_file()));
            if let Some(shell) = shell {
                let resolved = files.resolve(&shell).ok();
                script_reads.extend(sandbox::shell_folders(&shell, resolved.as_deref()));
            }
            let tell = events.clone();
            let scripts = ScriptRunner::new(
                node,
                runtime,
                data.join(runner::SETTINGS_FOLDER),
                script_reads,
                runner::TIME_LIMIT,
                Arc::new(move |card, id, outcome| {
                    // The core's thread is gone only when the program is
                    // stopping, and then the end has no reader.
                    let ran = Event::Ran { card, id, outcome };
                    if tell.send(Message::Event(ran, None)).is_err() {
                        note(Level::Verbose, "a script ended after the core stopped");
                    }
                }),
            );
            // A weave's folder checks itself with `stol`, so a script may
            // run the binary of the pinned release (`PROG-script-stol`).
            let kept = crate::stol::built(&data).ok().map(|built| built.path);
            Box::new(scripts.with_stol(kept))
        }
        Scripts::Refused => Box::new(NoRunner),
    };
    let character = {
        let registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
        if registry.character_named(&options.character).is_some() {
            options.character.clone()
        } else {
            registry
                .default_character()
                .map_or_else(|| options.character.clone(), |one| one.name.clone())
        }
    };
    let settings = Settings {
        dealer_speaks: false,
        character,
        model: run_model.clone(),
        tools: vec![
            Tool::Read,
            Tool::Edit,
            Tool::Write,
            Tool::Ls,
            Tool::Find,
            Tool::Grep,
            Tool::Run,
        ],
        scripts: matches!(plan.scripts, Scripts::Sandboxed { .. }),
        folder,
        data: data.clone(),
        permissions: Permissions::for_a_new_character(),
        registry: Arc::clone(&registry),
        version: String::from(env!("CARGO_PKG_VERSION")),
    };
    let tell = events.clone();
    let timers = Timers::new(
        runtime.clone(),
        Arc::new(move |card| {
            // The core's thread is gone only when the program is stopping,
            // and then the alarm has no reader.
            if tell
                .send(Message::Event(Event::Due { card }, None))
                .is_err()
            {
                note(Level::Verbose, "an alarm went off after the core stopped");
            }
        }),
    );
    let doers = crate::doers::sources_of(Arc::clone(&registry));
    // A tape starts from the store as it stands before the core's writer
    // opens it.
    let taping = if options.tape {
        let start = Start {
            settings: TapedSettings::from(&settings),
            doers: doers.len(),
        };
        let recorder = Recorder::begin(&data, &data.join(STORE), &start)
            .map_err(|err| made("the tape", err))?;
        Some((TapeDeck::recording(), Arc::new(recorder)))
    } else {
        None
    };
    // One writer commits every write in order, and a panic
    // inside one write fails that write alone.
    let store = SqliteStore::open(&data.join(STORE)).map_err(|err| made("the store", err))?;
    let writer = crate::writer::Writer::start(Box::new(store))
        .map_err(|err| made("the store's writer", err))?;
    // The adapter follows the registry, so a folder the run's store holds is
    // known to it at once (`FOLD-calls`): its place is resolved from the
    // folder's own record on every call. The folders there now are still
    // registered here, so one seeded into the store before start is known.
    let mut places = GitFolders::new(data.join("places")).following(Arc::clone(&registry));
    {
        let registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
        for folder in registry.folders() {
            places
                .register(folder)
                .map_err(|err| made("the folder's place", err))?;
        }
    }
    let ports = Ports {
        store: Box::new(writer),
        clock: Box::new(SystemClock),
        files: Box::new(files),
        host: Box::new(TracedHost::new(Box::new(link), tracer.clone())),
        source: Box::new(TracedSource::new(cards_source, tracer.clone())),
        runner: Box::new(TracedRunner::new(cards_runner, tracer.clone())),
        forge: Box::new(places),
        doers,
        probe: Box::new(crate::registry::Probe::new(
            client.clone(),
            runtime.clone(),
            Arc::clone(&env),
            env_file.path().to_path_buf(),
        )),
        mail: Box::new(thread_flow_channels::Mailboxes::new()),
        notify,
    };
    let ports = match &taping {
        Some((tape, _)) => tape.recording_ports(ports),
        None => ports,
    };
    // The core behind one lock, reached from the strand of each card. The
    // lock waits on the ports taking `&self`; the strands already keep each
    // card's order and carry a panic away from its neighbours.
    let mut core = Core::new(ports, settings);
    // The one adapter of the weave port (`WEAVE-adapter`), over a client of
    // its own that follows no redirect. A call blocks its thread on the
    // runtime, which a strand's work may do: it runs on the blocking pool,
    // never on a worker ([`crate::strands`]). A session that keeps a tape
    // gets no adapter, so it starts no weave; its weave port is the tape's,
    // which records every call with the refusal the port that fails every
    // call gives, so a replay answers each call from the tape.
    let adapter = if taping.is_none() {
        Some(HttpWeave::new(
            crate::weave::client()?,
            runtime.clone(),
            Arc::clone(&env),
        ))
    } else {
        None
    };
    if let Some(adapter) = &adapter {
        core.set_weave(Box::new(adapter.clone()));
    } else if let Some((tape, _)) = &taping {
        core.set_weave(Box::new(TapedWeave::new(
            tape.clone(),
            Some(Box::new(thread_flow_service::weaves::NotWired)),
        )));
    }
    core.set_free_port(Box::new(crate::weave::free_port));
    // The core reads the index the start opened, which the background run
    // below fills (`KB-start`).
    core.set_knowledge(knowledge.clone());
    // The weaves Thread Flow runs (`WEAVE-runs-start`): each is started
    // through the supervisor, on a thread of its own where a start may
    // block, so the server's start waits for none of them. A weave that
    // does not start stops nothing: why is kept in the registry and shown
    // on its row. The health of a started weave is asked through the same
    // adapter with a short wait, so one ask never holds a stop up. A
    // session that keeps a tape has no adapter, and so starts no weave.
    let weaves = match &adapter {
        Some(adapter) => {
            // A pin that does not read names a place no binary is at, and
            // the fault then says to run `cargo xtask stol`.
            let stol = crate::stol::built(&data)
                .map_or_else(|_| data.join(crate::stol::FOLDER), |built| built.path);
            let supervisor = crate::supervisor::Supervisor::new(
                stol,
                Box::new(SystemClock),
                Box::new(crate::supervisor::Sleep),
                Arc::clone(&env),
            );
            let views = views.clone();
            let again = events.clone();
            let runner = crate::weave_runs::Runner::new(
                supervisor,
                Box::new(DiskFiles),
                Box::new(adapter.clone().waiting_at_most(HEALTH_WAIT)),
                &data,
                Arc::clone(&registry),
                Box::new(move |said| {
                    for one in said {
                        note(Level::Warn, one);
                    }
                    // No screen is listening when this fails, and a screen
                    // asks for its view when it opens.
                    let sent = views.send(Sent {
                        screen: None,
                        view: http::as_json(&View::Changed),
                    });
                    if sent.is_err() {
                        note(Level::Verbose, "a weave changed with no screen to tell");
                    }
                    // A card whose doer waits for its task from a weave goes
                    // on once the weave is up (`WEAVE-first-task`).
                    if again.send(Message::Event(Event::Poll, None)).is_err() {
                        note(Level::Verbose, "a weave changed after the core stopped");
                    }
                }),
            )
            .falling_back_to(run_model.clone());
            let started = crate::weave_runs::start(runner)
                .map_err(|err| made("the thread that runs the weaves", err))?;
            Some(Arc::new(started))
        }
        None => None,
    };
    let core = Arc::new(Mutex::new(core));
    // The loop that reads each waiting card's record, over the same adapter
    // (`WEAVE-ask-again`). It asks the core who waits, reads outside the
    // core's lock, and tells the core what a read showed as an event on the
    // card's strand. A session that keeps a tape has no adapter, and so no
    // loop.
    let asking = match adapter {
        Some(adapter) => {
            let waiting = Arc::clone(&core);
            let tell = events.clone();
            let asking = crate::asking::Asking::new(
                Box::new(move || {
                    waiting
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .weave_waits()
                }),
                Box::new(adapter),
                Box::new(SystemClock),
                Box::new(move |read| {
                    // The core's thread is gone only when the program is
                    // stopping, and then the read has no reader.
                    if tell
                        .send(Message::Event(Event::Record(read), None))
                        .is_err()
                    {
                        note(Level::Verbose, "a record was read after the core stopped");
                    }
                }),
            );
            let started =
                crate::asking::start(Arc::new(asking), runtime.clone(), crate::asking::TURN)
                    .map_err(|err| made("the loop that reads waiting records", err))?;
            Some(started)
        }
        None => None,
    };
    let door_weaves = weaves.clone();
    let strands = Arc::new(Strands::new(runtime.clone()));
    let timers = Arc::new(Mutex::new(timers));
    let dispatcher = {
        let core = Arc::clone(&core);
        let strands = Arc::clone(&strands);
        let timers = Arc::clone(&timers);
        let tracer = tracer.clone();
        thread::Builder::new()
            .name(String::from("core-dispatch"))
            .spawn(move || {
                while let Ok(message) = inbox.recv() {
                    let (event, screen) = match message {
                        Message::Stop => break,
                        Message::Event(event, screen) => (event, screen),
                    };
                    let key = match event.card() {
                        Some(card) => Key::Card(card),
                        None => Key::Global,
                    };
                    let core = Arc::clone(&core);
                    let timers = Arc::clone(&timers);
                    let views = views.clone();
                    let tracer = tracer.clone();
                    let taping = taping.clone();
                    let weaves = weaves.clone();
                    strands.submit(key, move || {
                        // The card maker's path, followed step by step so a
                        // refusal shows in the log at the check that made it
                        // (`cardmaker.trace`, at warn: the program runs at
                        // info). What came in:
                        let said = match &event {
                            Event::Intent(Intent::Say {
                                card,
                                text,
                                request,
                            }) => Some((*card, text.len(), request.clone())),
                            _ => None,
                        };
                        if let Some((card, bytes, request)) = &said {
                            wrote!(warn,
                                target: CORE,
                                event = "cardmaker.trace",
                                step = "intent.say.received",
                                card = *card,
                                text_bytes = *bytes,
                                request = request.as_str(),
                            );
                        }
                        let handling = tracer.taken(&event);
                        let _inside = handling.enter();
                        let mut core = core.lock().unwrap_or_else(PoisonError::into_inner);
                        let (shown, faults, alarms) = match &taping {
                            Some((tape, recorder)) => {
                                let turn = tape.handle(&mut core, event);
                                if let Err(err) = recorder.keep(&turn) {
                                    note(Level::Error, &format!("the tape lost a turn: {err}"));
                                }
                                (turn.views, turn.faults, turn.alarms)
                            }
                            None => {
                                let shown = core.handle(event);
                                (shown, core.take_faults(), core.take_alarms())
                            }
                        };
                        if said.is_some() {
                            card_maker_said(&core, &shown, faults.len(), &said);
                        }
                        // A Settings operation may add or remove a weave
                        // Thread Flow runs, the person's own or a run's
                        // approved `add-weave`, so the runner looks again
                        // after each (`WEAVE-runs-start`, `WEAVE-propose-apply`).
                        let look = core.take_weaves_look();
                        drop(core);
                        if let Some(weaves) = weaves.filter(|_| look) {
                            weaves.look();
                        }
                        for view in shown {
                            let to = if matches!(view, View::Changed) {
                                None
                            } else {
                                screen.clone()
                            };
                            // No screen is listening when this fails, and a
                            // screen asks for its view when it opens.
                            let sent = views.send(Sent {
                                screen: to,
                                view: http::as_json(&view),
                            });
                            if sent.is_err() {
                                note(Level::Verbose, "a view had no screen to go to");
                            }
                        }
                        for fault in faults {
                            tracer.fault(&fault);
                        }
                        for alarm in alarms {
                            timers
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .apply(alarm);
                        }
                    });
                }
            })
            .map_err(|err| made("the core's dispatcher", err))?
    };
    let poll = if options.poll.is_zero() {
        None
    } else {
        let stop = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&stop);
        let events = events.clone();
        let every = options.poll;
        let handle = thread::Builder::new()
            .name(String::from("outside-poll"))
            .spawn(move || {
                while !told.load(Ordering::Relaxed) {
                    thread::park_timeout(every);
                    if told.load(Ordering::Relaxed) {
                        break;
                    }
                    if events.send(Message::Event(Event::Poll, None)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|err| made("the outside's poller", err))?;
        Some((stop, handle))
    };
    // The base over the program's own words is indexed in the background;
    // a run that fails is logged and stops nothing (`KB-start`).
    let (ended, indexed) = watch::channel(None);
    let index = Arc::clone(&knowledge);
    drop(runtime.spawn_blocking(move || {
        let started = std::time::Instant::now();
        let mut index = index.lock().unwrap_or_else(PoisonError::into_inner);
        let ran = index_own_words(&mut index);
        drop(index);
        let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match &ran {
            Ok(did) => {
                wrote!(info, target: PROGRAM, event = "knowledge.indexed", knowledge = crate::registry::OWN_WORDS, folders = did.folders, rebuilt = did.rebuilt, passages = did.passages, ms = ms);
            }
            Err(why) => {
                wrote!(warn, target: PROGRAM, event = "knowledge.index.failed", knowledge = crate::registry::OWN_WORDS, ms = ms, why = why.as_str());
            }
        }
        // No one waiting is no fault: the door may have gone.
        let _sent = ended.send(Some(ran));
    }));
    Ok(Running {
        events,
        host,
        dispatcher,
        poll,
        asking,
        weaves: door_weaves,
        token,
        registry,
        knowledge,
        indexed,
    })
}

/// Indexes the built-in base over the program's own words, and counts what
/// the run did: a folder whose revision did not change is not rebuilt.
fn index_own_words(index: &mut SqliteKnowledgeIndex) -> Result<Indexed, String> {
    let id = crate::registry::OWN_WORDS;
    let before = index.state(id).map_err(|err| err.to_string())?;
    let run = index.index(id).map_err(|err| err.to_string())?;
    let rebuilt = run
        .folders
        .iter()
        .filter(|one| before.rev_of(&one.folder) != Some(&one.rev))
        .count();
    let passages = index.passages(id).map_err(|err| err.to_string())?;
    Ok(Indexed {
        folders: run.folders.len(),
        rebuilt,
        passages,
    })
}

async fn serve(options: &Options, door: &Arc<Door>) -> Result<(), String> {
    // The program listens for its stop before it listens for a screen, so
    // a request to stop that comes once a screen can reach it is heard
    // (`WEAVE-stop-signal`).
    let mut requests = thread_flow_system::asked_to_stop()
        .map_err(|err| format!("a request to stop cannot be heard: {err}"))?;
    let intents = {
        let door = Arc::clone(door);
        Arc::new(move |intent: Intent, screen: Option<String>| door.send(intent, screen))
    };
    let protocol = options.origins.iter().fold(
        Protocol::new(intents, door.views.clone(), options.port)
            .locked(door.token())
            .watched(Arc::new(|what| log_seen(&what))),
        |protocol, origin| protocol.allowing(origin),
    );
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, options.port));
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .map_err(|err| format!("port {} on this device: {err}", options.port))?;
    let ip = address.ip().to_string();
    let port = address.port();
    wrote!(info, target: PROTOCOL, event = "protocol.listening", server.address = ip.as_str(), server.port = port);
    wrote!(info,
        target: NETWORK,
        event = "net.listening",
        server.address = ip.as_str(),
        server.port = port,
        network.transport = "tcp",
    );
    let leaving = Arc::clone(door);
    let served = axum::serve(listener, http::router(protocol, options.screens.clone()))
        .with_graceful_shutdown(async move {
            // A program that can no longer hear a request to stop would
            // outlive one, so it stops then too, and says why.
            if requests.next().await == Heard::ListeningEnded {
                note(
                    Level::Error,
                    "requests to stop can no longer be heard, so the program stops",
                );
            }
            // The stop began here. The listener goes on until every open
            // screen has let its stream go, which may be long after, so
            // the weaves are stopped now and not at the door's close
            // (`WEAVE-stop`).
            if tokio::task::spawn_blocking(move || leaving.leave())
                .await
                .is_err()
            {
                note(Level::Error, "stopping the weaves panicked");
            }
        });
    served
        .await
        .map_err(|err| format!("the listener stopped: {err}"))
}

/// Runs the hub: the core behind its door, carried over HTTP until the
/// program is told to stop.
///
/// # Errors
///
/// A line for the person when the program cannot start.
pub fn start(options: &Options, file: &FileSlot) -> Result<(), String> {
    let door = Arc::new(open(options, file)?);
    let served = door.runtime().clone().block_on(serve(options, &door));
    door.close();
    served
}

/// Writes `store.migrated` for a store that came forward, and gives the
/// copy's file name: the name alone, since the data folder's path names the
/// person.
fn told_migrated(migrated: &thread_flow_persistence::shape::Migrated) -> String {
    let backup = migrated
        .backup
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    wrote!(info,
        target: PROGRAM,
        event = "store.migrated",
        from = migrated.from,
        to = migrated.to,
        backup = backup.as_str(),
    );
    backup
}

/// Brings the store in `data` forward to the shape this build holds, keeping
/// a copy of it as it was first, and says what it did in a line for the
/// person. The log says it too, with `store.migrated`.
///
/// # Errors
///
/// A line for the person when the store cannot come forward.
pub fn migrate(data: &std::path::Path) -> Result<String, String> {
    let store = data.join(STORE);
    if !store.exists() {
        return Ok(format!(
            "no store in {}; nothing to bring forward",
            data.display()
        ));
    }
    let migrated = SqliteStore::migrate(&store).map_err(|err| format!("the store: {err}"))?;
    let Some(migrated) = migrated else {
        return Ok(format!(
            "the store in {} holds shape {}, the newest",
            data.display(),
            thread_flow_persistence::shape::SHAPE
        ));
    };
    let backup = told_migrated(&migrated);
    Ok(format!(
        "the store in {} came forward from shape {} to shape {}; its copy as it was is {backup}",
        data.display(),
        migrated.from,
        migrated.to
    ))
}

/// The program, from its command line to its exit status.
pub fn main(arguments: &[String], env: &dyn Fn(&str) -> Option<String>) -> ExitCode {
    match args::read(arguments, env) {
        Ok(Asked::Help) => {
            println!("{}", args::HELP);
            ExitCode::SUCCESS
        }
        Ok(Asked::Version) => {
            println!("{}", args::VERSION);
            ExitCode::SUCCESS
        }
        Ok(Asked::Run(options)) => {
            let file = FileSlot::default();
            let lines = subscriber_of(&plan(&options), std::io::stderr, file.clone());
            // Only a second `main` in one process finds a subscriber set,
            // as in the tests, and then it logs through the first.
            if tracing::subscriber::set_global_default(lines).is_err() {
                note(Level::Verbose, "the log was set up already");
            }
            if options.migrate {
                return match migrate(&options.data) {
                    Ok(said) => {
                        println!("{said}");
                        ExitCode::SUCCESS
                    }
                    Err(why) => {
                        note(Level::Error, &format!("cannot migrate: {why}"));
                        eprintln!("thread-flow-hub: {why}");
                        ExitCode::from(CANNOT_START)
                    }
                };
            }
            match start(&options, &file) {
                Ok(()) => ExitCode::SUCCESS,
                Err(why) => {
                    note(Level::Error, &format!("cannot start: {why}"));
                    eprintln!("thread-flow-hub: {why}");
                    ExitCode::from(CANNOT_START)
                }
            }
        }
        Err(why) => {
            eprintln!("thread-flow-hub: {why}");
            ExitCode::from(BAD_COMMAND_LINE)
        }
    }
}
