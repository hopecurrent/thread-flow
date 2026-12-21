// SPDX-License-Identifier: LicenseRef-Proprietary
//! The core's one entry: every intent from a screen and every record from the
//! model host comes in through [`Core::handle`], one at a time, and the views
//! to show come out. The core is the single writer of the store, the
//! sessions and the audit file (the spec's principle 3), and it runs the
//! outer loop: which card's character starts when.

use crate::assignments;
use crate::auditor;
use crate::cards::{self, Board, Session};
use crate::context;
use crate::dealer;
use crate::dispatch;
use crate::doers::{Strategy, Weights};
use crate::drafts::SentRef;
use crate::drafts::{self, Fields, Notes};
use crate::first::{self, Way};
use crate::look_up;
use crate::outside;
use crate::permissions::{self, Lines, Permissions};
use crate::probe::ProviderProbe;
use crate::resources::{CharacterSpec, Registry};
use crate::roles::Role;
use crate::runs::{self, CHARACTERS_MOST, HostState, Lasting, PROPOSALS_MOST, Pending, Run, Step};
use crate::search::{self, LINES_MOST};
use crate::sessions::{self, Audit, Decided};
use base64::Engine as _;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::time::{Duration, SystemTime};
use thread_flow_domain::assignment::{AssignmentState, WaitKind, WaitOn, WakeTo};
use thread_flow_domain::commitment::{Move, Party, State, What};
use thread_flow_domain::derived::{by_priority, ready};
use thread_flow_domain::entry::{Change, GateOutcome, Writer, gate_log};
use thread_flow_domain::evidence::Pointer;
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::resource::id_from_name;
use thread_flow_domain::scripts::{Script, ScriptKind};
use thread_flow_domain::task::Doer;
use thread_flow_domain::usage::ModelUse;
use thread_flow_ports::host::{
    CONTEXT_MESSAGES, Ending, FromHost, HostError, LINE_BYTES, Model, Outcome, Question, ToHost,
    Tool, WeaveNeed,
};
pub use thread_flow_ports::place::{OutsideEvent, OutsideKind};
use thread_flow_ports::{
    Clock, DoerInfo, DoerSource, Draft, Files, Forge, Knowledge, Landed, Mail, MailAccount,
    ModelHost, NOTICES_MOST, Notice, Notify, PartDraft, Runner, Slots, Source, Store, Weave,
};
use thread_flow_protocol::{
    Action, ActionKind, AdviceView, AttentionView, Decision, DoerPick, ErrorKind, Failed, Fault,
    HelpView, InboxRow, InboxView, Intent, LIMITS, Part, Permission, RunState, SettingsOp,
    SettingsView, ThreadMessageView, ThreadView, View, ViewRef, WeaveInput, WeaveRuns, cut, failed,
};

/// The largest file a run reads or writes in one step, in bytes: what fits a
/// record once it is base64.
pub const FILE_BYTES: usize = LINE_BYTES / 2;

/// The most files one search reads.
pub const SEARCHED_MOST: usize = 20_000;

/// An answer of lines, cut to [`LINES_MOST`].
fn lines(mut all: Vec<String>) -> Outcome {
    let more = all.len() > LINES_MOST;
    all.truncate(LINES_MOST);
    Outcome::Lines { lines: all, more }
}

/// The most explanations that run at once, beside the characters' runs.
pub const EXPLAINS_MOST: usize = 4;

/// The most model requests one explanation may make. It has no tools, so it
/// asks once; a host that asks more is stopped.
pub const EXPLAIN_REQUESTS_MOST: u32 = 3;

/// The most card makers that run at once, beside the characters' runs.
pub const DRAFTS_MOST: usize = 4;

/// The most model requests one run of the card maker may make: each tool
/// call, and the answer after it, is one.
pub const DRAFT_REQUESTS_MOST: u32 = 12;

/// The tools the card maker's last request offers: the ones that end its
/// work with a question or a draft (`CORE-maker-last`).
pub const DRAFT_LAST_TOOLS: [Tool; 3] = [Tool::Ask, Tool::Draft, Tool::Ready];

/// Why the card maker's run ended unfinished, for the log; the screens say it
/// in their own words (`CORE-maker-last`).
pub const DRAFT_UNFINISHED: &str =
    "the card maker's last request ended with neither a question nor a draft";

/// The most bytes of a run's words so far that the core keeps and a view
/// carries (`RUN-partial`).
pub const PARTIAL_BYTES: usize = 64 * 1024;

/// The most idempotency keys the core remembers.
pub const REQUESTS_KEPT: usize = 256;

pub use crate::permissions::NAME_BYTES;

/// What the composition root decides once, before the core starts.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The name of the person's character, as the cards show it.
    pub character: String,
    /// The model the characters use; none when none is set (`C-ai-optional`).
    pub model: Option<Model>,
    /// The tools a run is given.
    pub tools: Vec<Tool>,
    /// Whether a card's local scripts can run on this device: the program
    /// started with a sandbox for them. A run is not handed `run` when they
    /// cannot (`RUN-tools-here`).
    pub scripts: bool,
    /// The working folder, as the device resolves it.
    pub folder: PathBuf,
    /// The data folder, which holds the sessions and the audit file.
    pub data: PathBuf,
    /// What the characters may do.
    pub permissions: Permissions,
    /// The providers, characters, templates, and roles the person holds.
    pub registry: Arc<Mutex<Registry>>,
    /// The program's version, for the help.
    pub version: String,
    /// Whether the dealer may put its advice into one sentence. Off by
    /// default (`DEAL-speech`).
    pub dealer_speaks: bool,
}

/// What comes in.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
    /// An intent from a screen.
    Intent(Intent),
    /// A record from the model host.
    Host(FromHost),
    /// A run's time bound may have passed: an [`Alarm::Arm`] the core asked
    /// for has gone off. The core looks at its own clock, so an alarm that
    /// comes early, or one left from an earlier run on the card, stops
    /// nothing.
    Due {
        /// The card.
        card: u64,
    },
    /// A script the runner started for a card's run has ended.
    Ran {
        /// The card.
        card: u64,
        /// The question it answers.
        id: u64,
        /// How it ended.
        outcome: Outcome,
    },
    /// What the outside reported about a card's work (`OUT-once`).
    Outside(OutsideEvent),
    /// A poller's turn: read each folder from its cursor and apply what it
    /// reports (`OUT-cursor`).
    Poll,
    /// What one read of a waiting card's record showed
    /// (`WEAVE-ask-again`).
    Record(crate::weaves::RecordRead),
}

impl Event {
    /// The card this event belongs to, for the strand that keeps its order;
    /// none for an event that belongs to no single card.
    #[must_use]
    pub fn card(&self) -> Option<u64> {
        match self {
            Event::Due { card } | Event::Ran { card, .. } => Some(*card),
            Event::Record(read) => Some(read.card),
            Event::Outside(_) | Event::Poll => None,
            Event::Intent(intent) => match intent {
                Intent::Show {
                    view: ViewRef::Card { number },
                } => Some(*number),
                Intent::Show { .. }
                | Intent::Advise
                | Intent::NewCard { .. }
                | Intent::Settings { .. }
                | Intent::FromThread { .. } => None,
                Intent::Move { card, .. }
                | Intent::SetScripts { card, .. }
                | Intent::Report { card, .. }
                | Intent::Decide { card, .. }
                | Intent::Stop { card }
                | Intent::Explain { card }
                | Intent::PickDoer { card, .. }
                | Intent::AddDraft { card }
                | Intent::Later { card }
                | Intent::Retry { card }
                | Intent::SendToWeave { card, .. }
                | Intent::Answer { card, .. } => Some(*card),
                Intent::Say { card, .. } => *card,
            },
            Event::Host(record) => {
                let run = match record {
                    FromHost::Ask { run, .. }
                    | FromHost::Entry { run, .. }
                    | FromHost::Partial { run, .. }
                    | FromHost::Used { run, .. }
                    | FromHost::Settled { run, .. } => Some(run.as_str()),
                    FromHost::Fault { run, .. } => run.as_deref(),
                    FromHost::Ready { .. } => None,
                };
                run.and_then(runs::parse_run).map(|name| match name {
                    runs::RunName::Card(card)
                    | runs::RunName::Explain(card)
                    | runs::RunName::Draft(card) => card,
                })
            }
        }
    }
}

/// A timer the core asks the program around it for. The core keeps no
/// timer itself: the program arms one, and its firing comes back as
/// [`Event::Due`]. A card has one alarm at most; arming it again replaces
/// the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Alarm {
    /// Go off once, `after` from now, for the run on `card`.
    Arm {
        /// The card.
        card: u64,
        /// How long from now.
        after: Duration,
    },
    /// The run on `card` ended; its alarm, if one is armed, is not needed.
    Disarm {
        /// The card.
        card: u64,
    },
}

/// Every port the core reaches, as the composition root picked them.
pub struct Ports {
    /// The entries.
    pub store: Box<dyn Store + Send>,
    /// The time.
    pub clock: Box<dyn Clock + Send>,
    /// The device's files.
    pub files: Box<dyn Files + Send>,
    /// The process that holds the model's turns.
    pub host: Box<dyn ModelHost + Send>,
    /// The cards' files and their scratch areas.
    pub source: Box<dyn Source + Send>,
    /// The cards' scripts: the commands a card runs.
    pub runner: Box<dyn Runner + Send>,
    /// The folders' places: where a card's work happens, and its branch.
    pub forge: Box<dyn Forge + Send>,
    /// The sources of doers: the person, the person's characters.
    pub doers: Vec<Box<dyn DoerSource + Send>>,
    /// Tests a provider profile when Settings asks.
    pub probe: Box<dyn ProviderProbe + Send>,
    /// Reads the person's connected mailboxes.
    pub mail: Box<dyn Mail + Send>,
    /// Tells the wrapper when what wants the person changes.
    pub notify: Box<dyn Notify + Send>,
}

/// What a card maker's start on a card would read, branch by branch, as the
/// program's trace of it (`CORE-nowrite`: the core writes no log, so the
/// wrapper asks for these values and writes the lines itself).
///
/// It is a reading, not a step: it changes nothing, sends no run, and does
/// not probe `Source::open`, since probing it makes the card's scratch area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardMakerTrace {
    /// The card the start is for.
    pub card: u64,
    /// The role's name, as the undertaking says it.
    pub role: &'static str,
    /// The character named for the role in the registry's assignments, if one
    /// is named, whether or not it is enabled.
    pub role_assigned: Option<String>,
    /// The character the role runs as: the named one when it is enabled, else
    /// the registry's first enabled character.
    pub role_character: Option<String>,
    /// Whether the character the role runs as is enabled.
    pub role_character_enabled: Option<bool>,
    /// How many characters the registry holds, and how many of them enabled.
    pub characters: usize,
    /// How many of the registry's characters are enabled.
    pub characters_enabled: usize,
    /// The model `role_model(Role::CardMaker)` answers: the role character's
    /// `provider/model`, else `settings.model`; none is the `NoModel` refusal.
    pub role_model: Option<String>,
    /// `settings.model`, the fallback `role_model` reads.
    pub settings_model: Option<String>,
    /// Whether the core holds this card's state at all.
    pub card_known: bool,
    /// Whether a card maker is already drafting this card.
    pub drafting_already: bool,
    /// How many card makers run now, against [`DRAFTS_MOST`].
    pub drafting_count: usize,
    /// The most card makers that run at once.
    pub drafts_most: usize,
    /// The failure `start_card_maker` refuses with, as `KIND: text`, when it
    /// refuses before its first step; none when it would go on.
    pub refusal: Option<String>,
    /// `first_weave`'s answer, or its failure's words.
    pub first_weave: Result<Option<String>, String>,
    /// The session's entries, as a count, or the failure's words.
    pub entries: Result<usize, String>,
    /// How long the draft's system prompt would be, when the board reads.
    pub draft_system_bytes: Option<usize>,
}

/// thread-flow's core.
pub struct Core {
    store: Box<dyn Store + Send>,
    clock: Box<dyn Clock + Send>,
    files: Box<dyn Files + Send>,
    host: Box<dyn ModelHost + Send>,
    source: Box<dyn Source + Send>,
    runner: Box<dyn Runner + Send>,
    forge: Box<dyn Forge + Send>,
    doers: Vec<Box<dyn DoerSource + Send>>,
    probe: Box<dyn ProviderProbe + Send>,
    mail: Box<dyn Mail + Send>,
    weave: Box<dyn Weave + Send>,
    /// Finds a port free on loopback for an approved weave the call gave no
    /// port. The server finds it, since the service holds no socket.
    free_port: FreePort,
    /// The knowledge index the server opened at its start, shared with the
    /// server's own index run; none until the server hands it over
    /// (`KB-start`, `RUN-look-up`).
    knowledge: Option<SharedKnowledge>,
    notify: Box<dyn Notify + Send>,
    settings: Settings,
    /// What wanted the person at the last wake, and every notice already
    /// shown, so a restart and a flapping card do not make a stream.
    attention_seen: Option<BTreeSet<NoticeKey>>,
    attention_notified: BTreeSet<NoticeKey>,
    /// Whether the model host is up.
    host_state: HostState,
    /// The state of each card, the slice a card's strand owns (section 8.7).
    cards: BTreeMap<u64, CardState>,
    requests: VecDeque<(String, u64)>,
    /// The faults kept to show, oldest first, [`LIMITS`]`.faults` at most.
    faults: VecDeque<Fault>,
    /// The faults nobody has taken yet, for the program's log.
    untold: Vec<Fault>,
    /// The alarms nobody has taken yet, for the program to arm.
    alarms: Vec<Alarm>,
    /// Whether a Settings operation ran since the program last took this, so
    /// the weaves Thread Flow runs are looked at again (`WEAVE-runs-start`).
    weaves_look: bool,
    /// The strategy dispatch works to, and `balanced`'s weights (`DSP-strategy`).
    strategy: Strategy,
    weights: Option<Weights>,
    /// The advice of the current wake (`DEAL-one`).
    advice: Option<StoredAdvice>,
    /// The card whose advice sentence a model is writing now, and the advice
    /// key it was asked about.
    advising: Option<(u64, String)>,
    /// The keys applied from the outside, each folder's cursor, and the last
    /// fact each card saw (`OUT-once`).
    outside: outside::Ledger,
    /// Whether the outside ledger was read from the store.
    outside_ready: bool,
    /// Every wait on a weave's record, kept between events so the asking
    /// loop's turn reads the store only after something changed.
    weave_waits: Option<Vec<crate::weaves::Waiting>>,
}

/// One card maker at work.
#[derive(Clone, Debug)]
struct Drafting {
    /// The person's words it was started with.
    said: String,
    /// The model requests its run has made.
    requests: u32,
    /// Whether a permit let this run look at the working folder.
    read: bool,
    /// The ids of the weaves it was told of, the only ones it may choose
    /// (`WEAVE-first-set`).
    weaves: Vec<String>,
    /// Whether its run reached its last request (`CORE-maker-last`).
    last: bool,
    /// Whether its run asked for a request past its last, and was stopped.
    bound: bool,
    /// Whether its run asked the person, drafted, or said the draft is ready.
    ended: bool,
}

/// The state one card's strand owns: the run on
/// the card, whether the scheduler held it, its explanation, its card maker,
/// and what the core holds about its draft. It goes when the program ends;
/// what must outlast a restart lives in the store.
#[derive(Clone, Debug, Default)]
struct CardState {
    /// The run on this card, when one is at work.
    run: Option<Run>,
    /// Whether the scheduler held this card.
    held: bool,
    /// The card's explaining run, with the model requests it has made.
    explaining: Option<u32>,
    /// The card's advising run, when the dealer is putting the advice into
    /// words. It uses the explain run id, and writes no session.
    advising: Option<u32>,
    /// The card maker at work on this draft card.
    drafting: Option<Drafting>,
    /// What the core holds in memory about a draft card.
    notes: Notes,
    /// The question the card's character stopped on, until the person
    /// answers it. A restart loses it, as it loses a draft's notes.
    asked: Option<String>,
    /// The words a run's model request on this card has written so far,
    /// until its whole answer comes (`RUN-partial`). Memory only.
    partial: Option<String>,
    /// The gate this core started for the card's place, until the runner
    /// answers with its end.
    gate: Option<GateRun>,
    /// What the running weave last answered about the record the card was
    /// sent as, while it is on its way. Memory only: a restart reads the
    /// record again. The reading of a record at rest is not here: it is in
    /// persistence (`WEAVE-record-kept`).
    record: RecordShown,
    /// Whether the send to the card's first weave was tried and failed. Memory
    /// only: a restart tries the send once more, under the same key
    /// (`WEAVE-first-send`).
    unsent: bool,
}

/// What the card's view shows of its record besides the kept reading of it
/// at rest: where it stands, and the trouble of the last read while no read
/// has answered since.
#[derive(Clone, Debug, Default, PartialEq)]
struct RecordShown {
    /// The name of the state the record was last seen in.
    state: Option<String>,
    /// That state's `why`.
    why: Option<String>,
    /// Why the last read failed, until a read answers
    /// (`WEAVE-ask-trouble`).
    trouble: Option<String>,
    /// The person's answer to a returned record, while the patch that
    /// carried it has failed (`WEAVE-answer-failed`).
    answer: Option<String>,
}

/// The card's view of its record: the two ids, what the running weave last
/// answered, and whether the card asks the person about it. A record at
/// rest is shown from `kept`, the reading persistence holds, and from
/// nothing else, so the view is the same before and after a restart
/// (`WEAVE-record-kept`). The state's name, the `why`, and the fields go
/// out as text and are followed nowhere (`WEAVE-shown-as-text`).
fn record_view(
    sent: crate::weaves::Sent,
    shown: RecordShown,
    kept: Option<crate::weaves::Kept>,
    asks: bool,
    waits: bool,
) -> thread_flow_protocol::WeaveRecordView {
    let moving = thread_flow_protocol::WeaveRecordView {
        weave: sent.weave,
        record: sent.record,
        state: shown.state,
        why: shown.why,
        trouble: shown.trouble,
        asks,
        answer: shown.answer,
        waits,
        ..thread_flow_protocol::WeaveRecordView::default()
    };
    let Some(kept) = kept else {
        return moving;
    };
    thread_flow_protocol::WeaveRecordView {
        state: Some(kept.state),
        why: kept.why,
        rested: true,
        rest: kept.rest.map(crate::weave_view::rest_name),
        fields: kept.fields,
        fields_more: kept.more,
        ..moving
    }
}

/// The identity of one thing that wants the person: the card, the rule, and
/// the version of the entry that put it there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct NoticeKey {
    card: u64,
    rule: String,
    version: crate::attention::Version,
}

/// One gate the runner is running for a card's head.
#[derive(Clone, Debug, PartialEq, Eq)]
struct GateRun {
    /// The question id the runner's end names.
    id: u64,
    /// The folder whose gate runs.
    folder: String,
    /// The sha the gate runs on.
    sha: String,
}

/// The advice last derived for a wake, and whether its sentence is being
/// written now. A view between wakes serves this copy, so it costs nothing.
#[derive(Clone, Debug)]
struct StoredAdvice {
    /// What the advice was when it was derived, without the sentence.
    key: String,
    /// The advice as it stands.
    view: AdviceView,
    /// Whether a model is writing the sentence now.
    speaking: bool,
}

/// Why a run starts: on its own, or to go on from an answer the person gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Going {
    /// The character starts the card's work.
    On,
    /// The person answered the question that stopped the run, which goes on.
    FromAnAnswer,
}

fn device(error: &io::Error) -> Outcome {
    let kind = if error.kind() == io::ErrorKind::NotFound {
        HostError::NotFound
    } else {
        HostError::Device
    };
    Outcome::Failed {
        error: kind,
        text: error.to_string(),
    }
}

/// The message id the core gives a draft it sends: unique enough for one
/// mailbox, and the card it belongs to.
fn message_id(now: std::time::SystemTime, card: u64) -> String {
    let nanos = now
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or_default();
    format!("<{nanos}.{card}@thread-flow.invalid>")
}

fn emailed(to: &[String], subject: &str, body: &str) -> String {
    format!("{}\n{}\n{subject}\n{body}", to.join(", "), subject.len())
}

fn explain_failed(why: &str) -> View {
    View::Failed(failed(ErrorKind::ExplainFailed, why))
}

/// The context the core answers for one request: as the host built it when
/// it is longer than [`CONTEXT_MESSAGES`], else cut to fit the model's room,
/// or refused in words when it cannot fit (`RUN-context`).
fn fitted(messages: Vec<serde_json::Value>, room: Option<u64>) -> Outcome {
    if messages.len() > CONTEXT_MESSAGES {
        return Outcome::Context {
            messages,
            tools: None,
        };
    }
    match context::fitted(messages, room) {
        Ok(messages) => Outcome::Context {
            messages,
            tools: None,
        },
        Err(reason) => Outcome::Refused { reason },
    }
}

/// Finds a port free on loopback at this moment, for an approved weave the
/// call gave no port, or says why it found none (`WEAVE-propose-apply`).
pub type FreePort = Box<dyn Fn() -> Result<u16, String> + Send>;

/// The knowledge index the core reads, shared with the program that fills
/// it in the background (`KB-start`).
pub type SharedKnowledge = Arc<Mutex<dyn Knowledge + Send>>;

/// What the core finds until the server hands it a [`FreePort`]: no port.
fn no_free_port() -> Result<u16, String> {
    Err(String::from("this program finds no free port"))
}

fn refused(error: HostError, text: &str) -> Outcome {
    Outcome::Failed {
        error,
        text: text.to_owned(),
    }
}

/// What the person's yes to one proposed weave is bound to: its name, its
/// file's real place, its port or any, and each need with where it is
/// stated, one to a line (`WEAVE-propose-held`).
fn weave_bound(name: &str, file: &str, port: Option<u16>, needs: &[WeaveNeed]) -> String {
    let port = port.map_or_else(|| String::from("any"), |port| port.to_string());
    let needs = serde_json::to_string(needs).unwrap_or_default();
    format!("{name}\n{file}\n{port}\n{needs}")
}

/// Whether two bounds of [`weave_bound`] are of the same weave: the same
/// name or the same file. Neither holds a line break, since a call that
/// holds one is never proposed.
fn same_weave(one: &str, other: &str) -> bool {
    let mut one = one.lines();
    let mut other = other.lines();
    let (name, file) = (one.next(), one.next());
    let (other_name, other_file) = (other.next(), other.next());
    name.is_some() && (name == other_name || (file.is_some() && file == other_file))
}

/// The tools a doer's run gets: its own, and for every character but the
/// auditor, the question tool. A card from a thread also gets the email reply,
/// unless the run is the auditor's, whose kit is exactly the five read-and-
/// propose tools (`AUD-template`). A tool that cannot work on this device is
/// not handed out: `run`, where no script can run (`RUN-tools-here`); what
/// was left out is said, so the run is told why (`RUN-told-off`).
fn doer_tools(
    mut tools: Vec<Tool>,
    from_a_thread: bool,
    scripts: bool,
) -> (Vec<Tool>, Vec<context::Off>) {
    let mut off = Vec::new();
    if !scripts && tools.contains(&Tool::Run) {
        tools.retain(|tool| *tool != Tool::Run);
        off.push(context::Off::Scripts);
    }
    if tools.contains(&Tool::Propose) {
        return (tools, off);
    }
    if !tools.contains(&Tool::Ask) {
        tools.push(Tool::Ask);
    }
    if from_a_thread && !tools.contains(&Tool::Email) {
        tools.push(Tool::Email);
    }
    (tools, off)
}

/// The model the workspace's model table names, for a core the settings
/// gave none: the model the person set for a run, or the one the table
/// answers its calls with, since the store keeps the table a restart reads
/// (`CHAR-model`). A store that cannot be read, or holds no table, names
/// none, and then the workspace has no model until the person names one.
fn model_of_the_table(store: &dyn Store) -> Option<Model> {
    let kept = store.setting(crate::model_table::SETTING).ok().flatten()?;
    let text = String::from_utf8(kept).ok()?;
    crate::model_table::ModelTable::from_json(&text)
        .ok()?
        .model()
}

impl Core {
    /// A core over the ports the composition root picked. Each card works in
    /// a scratch area of `source`'s, its change lands when the person
    /// accepts it, and withdrawing it deletes the scratch area.
    ///
    /// A core handed no model still has the one the workspace's model table
    /// names, so the card maker's role always has a model the workspace
    /// already runs (`CHAR-model`, `C-ai-optional`).
    #[must_use]
    pub fn new(ports: Ports, settings: Settings) -> Core {
        let Ports {
            store,
            clock,
            files,
            host,
            source,
            runner,
            forge,
            doers,
            probe,
            mail,
            notify,
        } = ports;
        let mut settings = settings;
        if settings.model.is_none() {
            settings.model = model_of_the_table(store.as_ref());
        }
        Core {
            store,
            clock,
            files,
            host,
            source,
            runner,
            forge,
            doers,
            probe,
            mail,
            weave: Box::new(crate::weaves::NotWired),
            free_port: Box::new(no_free_port),
            knowledge: None,
            weave_waits: None,
            notify,
            settings,
            attention_seen: None,
            attention_notified: BTreeSet::new(),
            host_state: HostState::Down,
            cards: BTreeMap::new(),
            requests: VecDeque::new(),
            faults: VecDeque::new(),
            untold: Vec::new(),
            alarms: Vec::new(),
            weaves_look: false,
            strategy: Strategy::CapabilityFirst,
            weights: None,
            advice: None,
            advising: None,
            outside: outside::Ledger::default(),
            outside_ready: false,
        }
    }

    /// Reads the outside ledger from the store once. A core that never sees
    /// an outside fact, or asks for no card, reads nothing.
    fn ensure_outside(&mut self) {
        if self.outside_ready {
            return;
        }
        self.outside = outside::Ledger::load(self.store.as_ref()).unwrap_or_default();
        self.outside_ready = true;
    }

    /// One card's state, when the core holds any.
    fn card(&self, card: u64) -> Option<&CardState> {
        self.cards.get(&card)
    }

    /// One card's state, made from its session when the core holds none: a
    /// restart loses no ask, since a question no answer follows is still in
    /// the session. The rest of
    /// the state is memory only: a draft's notes, and the parts it suggested,
    /// which a restart ends.
    fn card_mut(&mut self, card: u64) -> &mut CardState {
        self.resume_ask(card);
        self.cards.entry(card).or_default()
    }

    /// What a card holds when the core first meets it, read back from what
    /// outlives it: the card's session.
    fn card_at_start(&self, card: u64) -> CardState {
        CardState {
            asked: self.open_question(card),
            notes: self.maker_notes(card),
            ..CardState::default()
        }
    }

    /// The card maker's side of a card, as its session last held it: the open
    /// question, whether it had enough, the doer the person picked, and the
    /// fan-out it suggested. A card never drafted has none.
    fn maker_notes(&self, card: u64) -> Notes {
        sessions::entries(self.files.as_ref(), &self.settings.data, card)
            .ok()
            .and_then(|entries| sessions::last_notes(&entries).cloned())
            .and_then(|notes| serde_json::from_value(notes).ok())
            .unwrap_or_default()
    }

    /// Writes the card maker's side of a card into its session, whole, so a
    /// restart brings the conversation back as it stood. A write the device
    /// refuses is a fault of the session, and the conversation goes on in
    /// memory (the owner, Nov 26, 2026).
    fn write_notes(&mut self, card: u64) {
        let notes = self
            .card(card)
            .map_or_else(Notes::default, |state| state.notes.clone());
        let Ok(notes) = serde_json::to_value(&notes) else {
            return;
        };
        let written = sessions::entries(self.files.as_ref(), &self.settings.data, card)
            .map_err(|err| err.to_string())
            .and_then(|entries| {
                // A turn that changed nothing adds nothing: the last entry the
                // session holds is the state, and a card nobody has drafted
                // needs no entry saying so.
                let last = sessions::last_notes(&entries);
                let same = last == Some(&notes);
                let quiet = last.is_none()
                    && self
                        .card(card)
                        .is_none_or(|state| state.notes == Notes::default());
                if same || quiet {
                    return Ok(());
                }
                let entry =
                    sessions::notes_entry(&entries, &notes, &sessions::rfc3339(self.clock.now()));
                sessions::append(self.files.as_mut(), &self.settings.data, card, &entry)
                    .map_err(|err| err.to_string())
            });
        if let Err(err) = written {
            self.fault(
                Part::Session,
                Some(card),
                &format!("the card maker's notes could not be written: {err}"),
            );
        }
    }

    /// The question a card's session waits on, when no answer follows it.
    fn open_question(&self, card: u64) -> Option<String> {
        sessions::entries(self.files.as_ref(), &self.settings.data, card)
            .ok()
            .and_then(|entries| sessions::open_question(&entries).map(str::to_owned))
    }

    /// Reads back what a card waits on, once: the first time the core meets a
    /// card, from its session. After that the map holds it, so a view and the
    /// scheduler see the ask without reading the session again.
    fn resume_ask(&mut self, card: u64) {
        if !self.cards.contains_key(&card) {
            let state = self.card_at_start(card);
            self.cards.insert(card, state);
        }
    }

    /// The same, for every card the board holds. The scheduler reads it before
    /// it decides what to start, so a card whose question the person has not
    /// answered is not started again after a restart.
    fn resume_asks(&mut self, board: &Board) {
        for id in board.graph.ids() {
            self.resume_ask(id.number());
        }
    }

    /// The run on a card.
    fn run(&self, card: u64) -> Option<&Run> {
        self.card(card).and_then(|state| state.run.as_ref())
    }

    /// The run on a card, to change it.
    fn run_mut(&mut self, card: u64) -> Option<&mut Run> {
        self.card_mut(card).run.as_mut()
    }

    fn character_named(&self, name: &str) -> Option<CharacterSpec> {
        self.settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .character_named(name)
            .cloned()
    }

    fn role_character(&self, role: Role) -> Option<CharacterSpec> {
        self.settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .character_for(role)
            .cloned()
    }

    /// The model a role's work runs on: the character the role names, else
    /// the person's default character, else the model the settings name. The
    /// settings name one even when the shell gave none, since the core takes
    /// it from the workspace's model table (`Core::new`), so the card maker's
    /// role has a model whenever the workspace has one at all.
    fn role_model(&self, role: Role) -> Option<Model> {
        self.role_character(role)
            .map(|one| Model {
                provider: one.provider,
                model: one.model,
            })
            .or_else(|| self.settings.model.clone())
    }

    fn role_permissions(&self, role: Role) -> Permissions {
        self.role_character(role)
            .map_or_else(|| self.settings.permissions.clone(), |one| one.permissions)
    }

    fn has_a_character(&self) -> bool {
        self.settings.model.is_some()
            || self
                .settings
                .registry
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .characters()
                .iter()
                .any(|one| one.enabled)
    }

    /// How many runs are at work.
    fn at_work(&self) -> usize {
        self.cards
            .values()
            .filter(|state| state.run.is_some())
            .count()
    }

    /// Whether another run may start.
    fn has_room(&self) -> bool {
        self.at_work() < CHARACTERS_MOST
    }

    /// Records a run on `card` as started at `now`. False, and nothing
    /// changes, when the card has a run already or no room is left.
    fn start_run(
        &mut self,
        card: u64,
        now: std::time::SystemTime,
        permissions: Permissions,
    ) -> bool {
        if self.run(card).is_some() || !self.has_room() {
            return false;
        }
        let mut run = Run::started_at(card, now);
        run.permissions = permissions;
        self.card_mut(card).run = Some(run);
        true
    }

    /// How many card makers are at work.
    fn drafting_count(&self) -> usize {
        self.cards
            .values()
            .filter(|state| state.drafting.is_some())
            .count()
    }

    /// How many explanations run.
    fn explaining_count(&self) -> usize {
        self.cards
            .values()
            .filter(|state| state.explaining.is_some())
            .count()
    }

    /// Puts `weave` in place of the port to the person's running weaves
    /// (`WEAVE-port`). Until the composition root calls this, the core
    /// holds [`crate::weaves::NotWired`], which fails every call; item T10
    /// of `design/notes/2026-12-14-weaves.md` wires the HTTP adapter here.
    pub fn set_weave(&mut self, weave: Box<dyn Weave + Send>) {
        self.weave = weave;
    }

    /// Puts `free_port` in place of the way to find a port free on loopback
    /// for an approved weave the call gave no port (`WEAVE-propose-apply`).
    /// The service holds no socket, so the server finds the port. Until the
    /// server calls this, the core finds none, and such a weave is not added.
    pub fn set_free_port(&mut self, free_port: FreePort) {
        self.free_port = free_port;
    }

    /// Puts `knowledge` in place as the index over the program's own words,
    /// which the server opened at its start and fills in the background
    /// (`KB-start`). Until the server calls this, the core holds no index.
    pub fn set_knowledge(&mut self, knowledge: SharedKnowledge) {
        self.knowledge = Some(knowledge);
    }

    /// Lets the dealer put its advice into words, or stops it. The setting is
    /// off when the core starts (`DEAL-speech`).
    pub fn set_dealer_speaks(&mut self, speaks: bool) {
        self.settings.dealer_speaks = speaks;
    }

    /// The alarms asked for since the last call, oldest first, for the
    /// program around the core to arm or take back.
    pub fn take_alarms(&mut self) -> Vec<Alarm> {
        std::mem::take(&mut self.alarms)
    }

    /// Whether a Settings operation ran since the last call, the person's or
    /// one a run's approved `add-weave` made: the program around the core
    /// then looks again for the weaves to start or stop (`WEAVE-runs-start`,
    /// `WEAVE-propose-apply`).
    pub fn take_weaves_look(&mut self) -> bool {
        std::mem::take(&mut self.weaves_look)
    }

    /// Ends every run, as when the host is gone, and takes back their
    /// alarms.
    fn end_every_run(&mut self) {
        let mut ended = Vec::new();
        for (card, state) in &mut self.cards {
            if state.run.take().is_some() {
                ended.push(*card);
            }
            state.explaining = None;
            state.advising = None;
            state.drafting = None;
        }
        self.advising = None;
        if let Some(advice) = &mut self.advice {
            advice.speaking = false;
        }
        for card in ended {
            self.alarms.push(Alarm::Disarm { card });
        }
    }

    /// An alarm went off for `card`. A run whose time is up is stopped; the
    /// host answers the stop with a settled record. A run with time left
    /// gets an alarm for the rest of it.
    fn due(&mut self, card: u64) -> Vec<View> {
        let now = self.clock.now();
        let Some(left) = self.run(card).and_then(|run| run.time_left(now)) else {
            return Vec::new();
        };
        if !left.is_zero() {
            self.alarms.push(Alarm::Arm { card, after: left });
            return Vec::new();
        }
        self.tell_host(
            Some(card),
            &ToHost::Stop {
                run: runs::run_id(card),
            },
        );
        self.fault(
            Part::Run,
            Some(card),
            "the run lasted longer than a run may and was stopped",
        );
        vec![View::Changed]
    }

    /// The faults kept since the last call, oldest first, for the program
    /// around the core to log. The screens get them in their views.
    pub fn take_faults(&mut self) -> Vec<Fault> {
        std::mem::take(&mut self.untold)
    }

    /// Keeps one fault for the person: on the status screen, and on its
    /// card's session when it has a card. A fault that cannot reach its
    /// session is a fault of its own.
    fn fault(&mut self, part: Part, card: Option<u64>, text: &str) {
        let text = text.trim();
        let fault = Fault {
            at: sessions::rfc3339(self.clock.now()),
            part,
            card,
            text: cut(
                if text.is_empty() {
                    sessions::NO_REASON
                } else {
                    text
                },
                LIMITS.text_bytes,
            ),
        };
        if let Some(card) = card
            && let Err(err) = self.write_fault(card, &fault)
        {
            self.keep(Fault {
                part: Part::Session,
                text: cut(
                    &format!("a fault could not be written to the session: {err}"),
                    LIMITS.text_bytes,
                ),
                ..fault.clone()
            });
        }
        self.keep(fault);
    }

    /// Writes a fault at the end of its card's session, unless the session
    /// already ends in a failure with the same words.
    fn write_fault(&mut self, card: u64, fault: &Fault) -> io::Result<()> {
        let entries = sessions::entries(self.files.as_ref(), &self.settings.data, card)?;
        if sessions::last_failure(&entries) == Some(fault.text.as_str()) {
            return Ok(());
        }
        let entry = sessions::fault_entry(&entries, fault);
        sessions::append(self.files.as_mut(), &self.settings.data, card, &entry)
    }

    /// Keeps a fault to show. One that is kept already, with the same part,
    /// card and words, is kept once, at its first time: a fault that comes
    /// back with every event is not news each time.
    fn keep(&mut self, fault: Fault) {
        let same = |kept: &Fault| {
            kept.part == fault.part && kept.card == fault.card && kept.text == fault.text
        };
        if self.faults.iter().any(same) {
            return;
        }
        if self.faults.len() == LIMITS.faults {
            self.faults.pop_front();
        }
        self.faults.push_back(fault.clone());
        self.untold.push(fault);
    }

    /// Sends the host one record. A host that takes none is gone, and its
    /// runs with it: that is a fault. Says whether the record went.
    fn tell_host(&mut self, card: Option<u64>, record: &ToHost) -> bool {
        match self.host.send(record) {
            Ok(()) => true,
            Err(err) => {
                self.host_state = HostState::Down;
                self.end_every_run();
                self.fault(
                    Part::Host,
                    card,
                    &format!("the model host took no record: {err}"),
                );
                false
            }
        }
    }

    /// Sends the host a run's start, with what only the program knows put
    /// before its instructions, whatever the run's role (`RUN-told-order`):
    /// who it is and where its model runs, as its provider's profile states
    /// it (`RUN-about-itself`), the date `now` falls on (`RUN-today`), and
    /// what is off on this device (`RUN-told-off`). Says whether the record
    /// went.
    fn tell_run(
        &mut self,
        card: u64,
        run: &ToHost,
        now: SystemTime,
        mut about: context::Told,
    ) -> bool {
        let mut told = run.clone();
        if let ToHost::Run { model, system, .. } = &mut told {
            let at = {
                let registry = self
                    .settings
                    .registry
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                registry.provider(&model.provider).map(|provider| {
                    if provider.hosted {
                        context::Where::Hosted(provider.label.clone())
                    } else {
                        context::Where::ThisDevice
                    }
                })
            };
            about.at = at;
            let offset = self.clock.offset(now);
            *system = format!("{}\n\n{system}", context::told(&about, now, offset));
        }
        self.tell_host(Some(card), &told)
    }

    /// The strategy dispatch works to.
    #[must_use]
    pub fn dispatch_strategy(&self) -> Strategy {
        self.strategy
    }

    /// Chooses the strategy dispatch works to, and `balanced`'s weights. A
    /// balanced strategy with no weights is refused (`DSP-balanced`).
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Refused`] when `balanced` is named without all three
    /// weights.
    pub fn set_dispatch_strategy(
        &mut self,
        strategy: Strategy,
        weights: Option<Weights>,
    ) -> Result<(), Failed> {
        if strategy == Strategy::Balanced && weights.is_none() {
            return Err(failed(
                ErrorKind::Refused,
                "balanced needs its money, time, and social weights",
            ));
        }
        self.strategy = strategy;
        self.weights = weights;
        Ok(())
    }

    /// One dispatch round over a board already read, for cards no longer
    /// being drafted. A card that names a doer is never touched
    /// (`DSP-invariants`). Says whether anything changed.
    fn dispatch_over(&mut self, board: &mut Board) -> Result<bool, Failed> {
        if !dispatch::pending(board, false) {
            return Ok(false);
        }
        let cast = self.doers();
        let decisions = dispatch::run_settled(
            self.store.as_mut(),
            board,
            &cast,
            self.strategy,
            self.weights,
            self.clock.now(),
        )?;
        Ok(!decisions.is_empty())
    }

    /// Every doer the sources know now, source by source.
    #[must_use]
    pub fn doers(&self) -> Vec<DoerInfo> {
        let slots = Slots {
            at_work: self.at_work(),
            most: CHARACTERS_MOST,
        };
        self.doers
            .iter()
            .flat_map(|source| source.doers(&slots))
            .collect()
    }

    /// Lands a card's change before the person's accept is written, so an
    /// accepted card's change is on its target. A code card lands through
    /// its folder's gate and merge (`GATE-run`, `MERGE-once`); any other card
    /// lands through its source. A conflict refuses the accept and changes
    /// nothing.
    fn land(&mut self, card: u64) -> Result<(), Failed> {
        let (mut board, id) = self.board_of(card)?;
        let Some(task) = board.graph.task(id) else {
            return Err(failed(ErrorKind::NoSuchCard, &card.to_string()));
        };
        if task.commitment().state().is_ended() {
            // The move's own check says why.
            return Ok(());
        }
        let message = task.what().as_str().to_owned();
        // A code run ends waiting on its folder's gate, and that wait is the
        // card's durable sign that its change lands by a merge. Its accept
        // reads the gate even while the card still stands promised, before
        // a green gate reports it done. A wait on a weave's record is a
        // `Work` wait too, and is no gate: its card lands as any other card
        // does, and the accept leaves the wait as it is
        // (`WEAVE-rest-not-done`).
        let through_merge = board.assignments.wait(id).is_some_and(|wait| {
            wait.on().kind() == WaitKind::Work && crate::weaves::named(wait.on()).is_none()
        });
        if through_merge {
            return self.land_through_merge(&mut board, id);
        }
        if !cards::actions(&board, id).contains(&Action::Accept) {
            // The move's own check says why.
            return Ok(());
        }
        match self.source.land(card, &message) {
            Ok(Landed::Nothing | Landed::Landed(_)) => Ok(()),
            Ok(Landed::Conflict(files)) => {
                let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
                Err(failed(
                    ErrorKind::Refused,
                    &cut(
                        &format!("the change conflicts in {}", files.join(", ")),
                        LIMITS.text_bytes,
                    ),
                ))
            }
            Err(err) => Err(failed(
                ErrorKind::Refused,
                &format!("the change could not land: {err}"),
            )),
        }
    }

    /// Lands a code card's change by merging the sha its gate passed. The
    /// gate entry must be green and for the place's head, and the merge key
    /// must not have landed before (`GATE-fresh`, `MERGE-once`).
    fn land_through_merge(&mut self, board: &mut Board, id: TaskId) -> Result<(), Failed> {
        let card = id.number();
        let Some(folder) = self.folder_for(board, id) else {
            return Err(failed(
                ErrorKind::Refused,
                &format!("the gate of card {card} names no folder"),
            ));
        };
        let head = self
            .run(card)
            .and_then(|run| run.at.as_ref())
            .map(|at| at.place.head.clone())
            .or_else(|| self.forge.head(&folder.id, card).ok().map(|head| head.sha))
            .ok_or_else(|| {
                failed(
                    ErrorKind::Refused,
                    &format!("card {card} has no place head to merge"),
                )
            })?;
        let gate = board
            .entries
            .iter()
            .rev()
            .find_map(|entry| match &entry.change {
                Change::Gate {
                    card: about,
                    folder: at,
                    sha,
                    outcome,
                    ..
                } if about.number() == card && at == &folder.id => Some((sha.clone(), *outcome)),
                _ => None,
            });
        let Some((gate_sha, outcome)) = gate else {
            return Err(failed(
                ErrorKind::Refused,
                &format!(
                    "the gate has no entry for sha {head} of card {card} in folder {}",
                    folder.id
                ),
            ));
        };
        if gate_sha != head {
            return Err(failed(
                ErrorKind::Refused,
                &format!("the gate's entry is for sha {gate_sha}, not the place's head {head}"),
            ));
        }
        if !outcome.is_green() {
            return Err(failed(
                ErrorKind::Refused,
                &format!("the gate's entry for sha {head} is red"),
            ));
        }
        // A green gate is what the code run promised; reporting it done lets
        // the person's accept take the work (`MERGE-once`).
        self.report_gate(id, &head)?;
        let branch = folder.branch.clone();
        let merged = board.entries.iter().any(|entry| {
            matches!(
                &entry.change,
                Change::Merge {
                    folder: at,
                    branch: on,
                    sha,
                    ..
                } if at == &folder.id && on == &branch && sha == &head
            )
        });
        if merged {
            return Err(failed(
                ErrorKind::Refused,
                &format!(
                    "sha {head} already merged on {branch} of folder {}",
                    folder.id
                ),
            ));
        }
        match self.forge.merge(&folder.id, &branch, &head) {
            Ok(
                thread_flow_ports::place::Merge::Done | thread_flow_ports::place::Merge::Already,
            ) => {
                let now = self.clock.now();
                cards::write(
                    self.store.as_mut(),
                    &mut board.graph,
                    Writer::Person,
                    now,
                    Change::Merge {
                        card: id,
                        folder: folder.id.clone(),
                        branch,
                        sha: head,
                    },
                )?;
                if let Err(err) = self.forge.forget(&folder.id, card) {
                    self.fault(
                        Part::Source,
                        Some(card),
                        &format!("the place of card {card} could not be removed: {err}"),
                    );
                }
                Ok(())
            }
            Ok(thread_flow_ports::place::Merge::Conflict(files)) => {
                let files: Vec<String> = files
                    .iter()
                    .map(|file| file.display().to_string())
                    .collect();
                self.back_to_promised(board, id)?;
                Err(failed(
                    ErrorKind::Refused,
                    &cut(
                        &format!(
                            "the change conflicts in {}; the folder and the place are as they were",
                            files.join(", ")
                        ),
                        LIMITS.text_bytes,
                    ),
                ))
            }
            Err(err) => Err(failed(
                ErrorKind::Refused,
                &format!("the change could not merge: {err}"),
            )),
        }
    }

    /// The reject move's shape after a merge conflict: a reported card goes
    /// back to promised, and a card already promised stays there.
    fn back_to_promised(&mut self, board: &mut Board, id: TaskId) -> Result<(), Failed> {
        let reported = board
            .graph
            .task(id)
            .is_some_and(|task| task.commitment().state() == State::ReportedDone);
        if !reported {
            return Ok(());
        }
        let now = self.clock.now();
        cards::write(
            self.store.as_mut(),
            &mut board.graph,
            Writer::Person,
            now,
            Change::Make {
                task: id,
                by: Party::Requester,
                mv: Move::Reject,
            },
        )
    }

    /// Takes one event and gives the views to show, in order. An intent's
    /// answer goes to the screen that sent it; [`View::Changed`] goes to
    /// every screen.
    pub fn handle(&mut self, event: Event) -> Vec<View> {
        // Showing a screen enters and ends no wait; any other event may.
        if !matches!(&event, Event::Intent(Intent::Show { .. })) {
            self.weave_waits = None;
        }
        self.seed_attention(&event);
        let asked = matches!(&event, Event::Host(FromHost::Ask { .. }));
        let told = self.untold.len();
        let looked = self.weaves_look;
        let mut views = self.handled(event);
        // A weave a run added changes the Settings view the screens show.
        if asked && self.weaves_look && !looked && !views.contains(&View::Changed) {
            views.push(View::Changed);
        }
        // A question and a proposal live in the run, not in the store, so the
        // board is read after one to see what now wants the person.
        if asked {
            self.notice_now();
        }
        // A new fault changes what the screens show.
        if self.untold.len() > told && !views.contains(&View::Changed) {
            views.push(View::Changed);
        }
        views
    }

    /// Reads the board after an in-memory change and shows the transition.
    fn notice_now(&mut self) {
        if let Ok(board) = cards::load(self.store.as_ref()) {
            let entries = self.attention_entries(&board);
            self.notice_transition(&entries);
        }
    }

    /// Whether this event can change what wants the person. A view that
    /// carries attention builds its own baseline, and a record that changes
    /// no card is quiet, so neither needs a read before the event.
    fn changes_attention(event: &Event) -> bool {
        match event {
            Event::Intent(intent) => !matches!(
                intent,
                Intent::Show { .. } | Intent::Advise | Intent::Settings { .. }
            ),
            Event::Host(
                FromHost::Ask { .. } | FromHost::Settled { .. } | FromHost::Fault { .. },
            ) => true,
            Event::Host(
                FromHost::Entry { .. }
                | FromHost::Partial { .. }
                | FromHost::Used { .. }
                | FromHost::Ready { .. },
            ) => false,
            Event::Due { .. } => false,
            Event::Ran { .. } => true,
            Event::Outside(_) | Event::Poll | Event::Record(_) => true,
        }
    }

    /// Establishes what wanted the person before the first event that can
    /// change it. A core that starts over a store emits nothing for what was
    /// already true (`NOTIFY-restart`).
    fn seed_attention(&mut self, event: &Event) {
        if self.attention_seen.is_some() || !Self::changes_attention(event) {
            return;
        }
        if let Ok(board) = cards::load(self.store.as_ref()) {
            let entries = self.attention_entries(&board);
            let keys = Self::keys(&entries);
            self.attention_notified.extend(keys.iter().cloned());
            self.attention_seen = Some(keys);
        }
    }

    /// The identity of every entry in an attention set.
    fn keys(entries: &[crate::attention::Entry]) -> BTreeSet<NoticeKey> {
        entries
            .iter()
            .map(|entry| NoticeKey {
                card: entry.card.number(),
                rule: entry.rule.to_owned(),
                version: entry.version,
            })
            .collect()
    }

    fn handled(&mut self, event: Event) -> Vec<View> {
        match event {
            Event::Intent(intent) => {
                // A look changes no card, so it sends none.
                let looks = matches!(intent, Intent::Show { .. });
                let view = self.intent(intent).unwrap_or_else(View::Failed);
                let mut views = vec![view];
                if !looks {
                    views.extend(self.send_first());
                }
                views.extend(self.schedule());
                views
            }
            Event::Host(record) => {
                let mut views = self.host_record(record);
                views.extend(self.send_first());
                views.extend(self.schedule());
                views
            }
            Event::Due { card } => self.due(card),
            Event::Outside(event) => self.outside(event),
            Event::Record(read) => {
                let mut views = self.record_read(read);
                // A record that finished gives a card's doer its task.
                if !views.is_empty() {
                    views.extend(self.schedule());
                }
                views
            }
            Event::Poll => {
                let events = self.poll_outside();
                let mut views = Vec::new();
                for event in events {
                    views.extend(self.outside(event));
                }
                views.extend(self.send_first());
                views.extend(self.schedule());
                views
            }
            Event::Ran { card, id, outcome } => {
                // A gate is not a model run: its end is the result the
                // person's accept reads (`GATE-run`).
                if self
                    .card(card)
                    .and_then(|state| state.gate.as_ref())
                    .is_some_and(|gate| gate.id == id)
                {
                    return self.gate_ran(card, outcome);
                }
                // A run that ended meanwhile has no one to answer.
                if self.run(card).is_some() {
                    self.reply(id, outcome);
                }
                Vec::new()
            }
        }
    }

    /// Every card that waits on a weave's record now, for the server's
    /// asking loop: the loop reads these records and no other
    /// (`WEAVE-ask-again`). A store that cannot be read answers none.
    pub fn weave_waits(&mut self) -> Vec<crate::weaves::Waiting> {
        if let Some(kept) = &self.weave_waits {
            return kept.clone();
        }
        let Ok(board) = cards::load(self.store.as_ref()) else {
            return Vec::new();
        };
        let waits = {
            let registry = self
                .settings
                .registry
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            crate::weaves::waiting(&board.assignments, &registry)
        };
        self.weave_waits = Some(waits.clone());
        waits
    }

    /// Takes what one read of a waiting card's record showed
    /// (`WEAVE-ask-again`). A read of a record the card no longer waits on
    /// changes nothing. A record that moves, and a read that fails, keep the
    /// card waiting and show in its view (`WEAVE-ask-moving`,
    /// `WEAVE-ask-trouble`); a record no longer held ends the wait failed
    /// (`WEAVE-ask-gone`); a record at rest goes to [`Core::record_rests`].
    fn record_read(&mut self, read: crate::weaves::RecordRead) -> Vec<View> {
        use crate::weaves::{Seen, Sent};
        let card = read.card;
        let Ok((mut board, id)) = self.board_of(card) else {
            return Vec::new();
        };
        let sent = Sent {
            weave: read.weave,
            record: read.record,
        };
        if crate::weaves::waited(&board.assignments, id).as_ref() != Some(&sent) {
            return Vec::new();
        }
        let before = self
            .card(card)
            .map(|state| state.record.clone())
            .unwrap_or_default();
        let mut shown = before.clone();
        shown.trouble = None;
        let ended = match read.seen {
            Seen::Moving { state, why } => {
                shown.state = Some(state);
                shown.why = why;
                Ok(())
            }
            Seen::Trouble { reason, text } => {
                shown.trouble = Some(cut(&format!("{reason}: {text}"), LIMITS.text_bytes));
                Ok(())
            }
            Seen::Gone => self.record_gone(&mut board, id, &sent),
            Seen::Resting(rested) => {
                shown.state = Some(rested.state.clone());
                shown.why.clone_from(&rested.why);
                // The reading the card shows is kept, in place of any the
                // card had, so a restart shows the same
                // (`WEAVE-record-kept`).
                let reading = crate::weaves::Kept::of(&sent, &rested);
                if let Err(err) = crate::weaves::keep(self.store.as_mut(), id, &reading) {
                    self.fault(
                        Part::Run,
                        Some(card),
                        &format!(
                            "the reading of the record {} was not kept: {err}",
                            sent.record
                        ),
                    );
                }
                self.record_rests(&mut board, id, &sent, &rested)
            }
        };
        if let Err(broken) = ended {
            self.fault(Part::Run, Some(card), &broken.text);
        }
        // The wait on the record ended: the card woke, or waits on the
        // person now. Either may change what wants the person.
        let woke = crate::weaves::waited(&board.assignments, id).is_none();
        if shown == before && !woke {
            return Vec::new();
        }
        self.card_mut(card).record = shown;
        if woke {
            let entries = self.attention_entries(&board);
            self.notice_transition(&entries);
        }
        vec![View::Changed]
    }

    /// The running weave no longer holds the record a card waits on: the
    /// assignment wakes to failed, with a fault that names the weave and the
    /// record id (`WEAVE-ask-gone`).
    fn record_gone(
        &mut self,
        board: &mut Board,
        id: TaskId,
        sent: &crate::weaves::Sent,
    ) -> Result<(), Failed> {
        let writer = assignments::writer_for(board, id);
        let now = self.clock.now();
        assignments::wake(self.store.as_mut(), board, writer, now, id, WakeTo::Failed)?;
        self.fault(
            Part::Run,
            Some(id.number()),
            &format!(
                "the weave {} no longer holds the record {} of card {}",
                sent.weave,
                sent.record,
                id.number()
            ),
        );
        Ok(())
    }

    /// The record a card waits on has come to rest: the one entry for what
    /// the card then does. `rested` holds the state's name, its kind of rest
    /// or none, its `why`, and the record's fields, as the running weave
    /// last answered them, and nothing here names a state
    /// (`WEAVE-no-names`).
    ///
    /// One arm for each kind of rest (`specs/11-weaves.md`, section 2.6):
    /// `returned` asks the person ([`Core::record_returned`]); `failed`
    /// wakes the assignment to failed, with a fault
    /// ([`Core::record_failed`]); `finished` and `forwarded` wake it to
    /// finished, and the view says which (`WEAVE-rest-finished`,
    /// `WEAVE-rest-forwarded`). A forwarded record is posted nowhere from
    /// here: where it goes next is not the weave's to say. No arm moves the
    /// card: only the person's accept does (`WEAVE-rest-not-done`). A
    /// resting state that says no `rests` wakes the assignment to finished
    /// too, and the view shows the state's name and the fields as they are,
    /// with no kind of rest (`WEAVE-rest-none`).
    fn record_rests(
        &mut self,
        board: &mut Board,
        id: TaskId,
        sent: &crate::weaves::Sent,
        rested: &crate::weaves::Rested,
    ) -> Result<(), Failed> {
        use crate::weave_reading::Rest;
        let writer = assignments::writer_for(board, id);
        let now = self.clock.now();
        match rested.rest {
            Some(Rest::Returned) => self.record_returned(board, id, writer, now),
            Some(Rest::Failed) => self.record_failed(board, id, writer, now, sent, rested),
            Some(Rest::Finished | Rest::Forwarded) | None => assignments::wake(
                self.store.as_mut(),
                board,
                writer,
                now,
                id,
                WakeTo::Finished,
            ),
        }
    }

    /// The record rests as failed: the assignment wakes to failed, and a
    /// fault among the card's faults holds the state's name, its `why`, and
    /// the record id (`WEAVE-rest-failed`).
    fn record_failed(
        &mut self,
        board: &mut Board,
        id: TaskId,
        writer: Writer,
        now: SystemTime,
        sent: &crate::weaves::Sent,
        rested: &crate::weaves::Rested,
    ) -> Result<(), Failed> {
        assignments::wake(self.store.as_mut(), board, writer, now, id, WakeTo::Failed)?;
        self.fault(
            Part::Run,
            Some(id.number()),
            &crate::weaves::failed_words(sent, rested),
        );
        Ok(())
    }

    /// The record came back for an answer: the card's one wait becomes a
    /// `Person` wait on the owner, which puts the card in the attention set
    /// (`WEAVE-rest-returned`, `ATTN-wait-ended`). A wait is left only by
    /// waking (`ASG-wake`), so the assignment wakes to running and waits
    /// again. The wait no longer names the record, so the server stops
    /// reading it; the entries still say which record the answer goes to
    /// ([`crate::weaves::returned`]).
    fn record_returned(
        &mut self,
        board: &mut Board,
        id: TaskId,
        writer: Writer,
        now: SystemTime,
    ) -> Result<(), Failed> {
        assignments::wake(
            self.store.as_mut(),
            board,
            writer.clone(),
            now,
            id,
            WakeTo::Running,
        )?;
        assignments::wait(
            self.store.as_mut(),
            board,
            writer,
            now,
            id,
            crate::weaves::wait_on_owner(),
            None,
            Some(assignments::CHECK_AGAIN),
        )
    }

    /// The commit a card's place in `folder` stands on, when it has one.
    fn place_head(&self, folder: &str, card: u64) -> Option<String> {
        self.run(card)
            .and_then(|run| run.at.as_ref())
            .filter(|at| at.folder == folder)
            .map(|at| at.place.head.clone())
            .or_else(|| self.forge.head(folder, card).ok().map(|head| head.sha))
    }

    /// The card an outside fact is about: the one whose branch it names, or
    /// the one card whose place stands on the sha it names. Any other fact is
    /// about no card, and none is picked for it (`OUT-card`).
    fn event_card(&self, board: &Board, event: &OutsideEvent) -> Option<TaskId> {
        let head = |id: &TaskId| self.place_head(&event.folder, id.number());
        if let Some(branch) = event.kind.branch() {
            return runs::card_of_branch(branch)
                .map(TaskId::numbered)
                .filter(|id| board.graph.task(*id).is_some() && head(id).is_some());
        }
        let mut there = board
            .graph
            .ids()
            .into_iter()
            .filter(|id| head(id).as_deref() == Some(event.sha()));
        match (there.next(), there.next()) {
            (Some(id), None) => Some(id),
            _ => None,
        }
    }

    /// Why an outside fact does not change its card, when it does not. A
    /// fact for another sha is ignored with the sha it names (`OUT-stale`).
    fn outside_ignored(&self, board: &Board, id: TaskId, event: &OutsideEvent) -> Option<String> {
        let card = id.number();
        let Some(folder) = self.folder_for(board, id) else {
            return Some(format!("card {card} names no folder"));
        };
        if folder.id != event.folder {
            return Some(format!(
                "the fact is for folder {}, and card {card} is in {}",
                event.folder, folder.id
            ));
        }
        let sha = event.sha();
        if sha.is_empty() {
            return None;
        }
        match self.place_head(&event.folder, card) {
            Some(head) if head != sha => Some(format!(
                "the fact is for sha {sha}, and card {card} is at {head}"
            )),
            _ => None,
        }
    }

    /// Applies what the outside reported once (`OUT-once`). A duplicate key
    /// changes nothing. A fact for another sha is recorded with its reason
    /// and ignored (`OUT-stale`), and a fact about no card is not kept
    /// (`OUT-card`).
    fn outside(&mut self, event: OutsideEvent) -> Vec<View> {
        self.ensure_outside();
        let key = event.key();
        let strange = |branch| runs::card_of_branch(branch).is_none();
        if self.outside.has(&key) || event.kind.branch().is_some_and(strange) {
            return Vec::new();
        }
        let Ok(mut board) = cards::load(self.store.as_ref()) else {
            return vec![View::Failed(failed(
                ErrorKind::BrokenStore,
                "the outside fact could not be read against the cards",
            ))];
        };
        let Some(id) = self.event_card(&board, &event) else {
            return Vec::new();
        };
        let reason = self.outside_ignored(&board, id, &event);
        let applied = reason.is_none();
        let view = outside::view(&event, applied, reason.clone());
        self.outside.record(key, id, view);
        if let Err(err) = self.outside.keep(self.store.as_mut()) {
            self.fault(
                Part::Store,
                Some(id.number()),
                &format!("the outside fact was not kept: {err}"),
            );
        }
        if applied && let Err(broken) = self.apply_outside(&mut board, id, &event) {
            self.fault(Part::Run, Some(id.number()), &broken.text);
        }
        let entries = self.attention_entries(&board);
        self.notice_transition(&entries);
        vec![View::Changed]
    }

    /// Reads every folder from the cursor the last poll reached, and answers
    /// the outside events it found. A folder never polled starts at its
    /// branches as they are now, and a poll that finds nothing writes nothing
    /// (`OUT-cursor`).
    pub fn poll_outside(&mut self) -> Vec<OutsideEvent> {
        self.ensure_outside();
        let folders = {
            let registry = self
                .settings
                .registry
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            registry
                .folders()
                .iter()
                .map(|folder| folder.id.clone())
                .collect::<Vec<_>>()
        };
        let mut found = Vec::new();
        let mut moved = false;
        for id in folders {
            let after = self.outside.cursor(&id);
            let Ok((events, next)) = self.forge.observe(&id, after) else {
                continue;
            };
            if after != Some(&next) {
                self.outside.advance(&id, next);
                moved = true;
            }
            found.extend(events);
        }
        if moved && let Err(err) = self.outside.keep(self.store.as_mut()) {
            self.fault(
                Part::Store,
                None,
                &format!("the outside cursor was not kept: {err}"),
            );
        }
        found
    }

    /// The wake table and the record each outside fact makes (`OUT-wake`).
    /// The routine names which wake follows which; a fact for another sha
    /// never reaches here.
    fn apply_outside(
        &mut self,
        board: &mut Board,
        id: TaskId,
        event: &OutsideEvent,
    ) -> Result<(), Failed> {
        let card = id.number();
        let now = self.clock.now();
        let writer = assignments::writer_for(board, id);
        let waiting = board.assignments.wait(id).is_some();
        let fail = |text: &str| failed(ErrorKind::Refused, &cut(text, LIMITS.text_bytes));
        match &event.kind {
            // The run that pushed the branch entered the wait on its gate.
            OutsideKind::Pushed { .. } => {}
            OutsideKind::GatePassed { sha, entry } => {
                let log = if entry.trim().is_empty() {
                    String::from("the gate passed")
                } else {
                    gate_log(entry)
                };
                self.write_gate(card, &event.folder, sha, GateOutcome::Green, &log);
                if outside::reviewed(board, id) {
                    if waiting {
                        assignments::wake(
                            self.store.as_mut(),
                            board,
                            writer.clone(),
                            now,
                            id,
                            WakeTo::Running,
                        )?;
                    }
                    assignments::ensure_running(
                        self.store.as_mut(),
                        board,
                        writer.clone(),
                        now,
                        id,
                    )?;
                    let who = outside::reviewer(board, id);
                    assignments::wait(
                        self.store.as_mut(),
                        board,
                        writer,
                        now,
                        id,
                        WaitOn::Person { who },
                        None,
                        Some(assignments::CHECK_AGAIN),
                    )?;
                } else {
                    if waiting {
                        assignments::wake(
                            self.store.as_mut(),
                            board,
                            writer,
                            now,
                            id,
                            WakeTo::Running,
                        )?;
                    }
                    self.report_gate(id, sha)?;
                }
            }
            OutsideKind::GateFailed { sha, log_tail } => {
                self.write_gate(
                    card,
                    &event.folder,
                    sha,
                    GateOutcome::Red,
                    &gate_log(log_tail),
                );
                if waiting {
                    assignments::wake(
                        self.store.as_mut(),
                        board,
                        writer,
                        now,
                        id,
                        WakeTo::Running,
                    )?;
                } else {
                    assignments::ensure_running(self.store.as_mut(), board, writer, now, id)?;
                }
            }
            OutsideKind::ReviewAsked { who, .. } => {
                if waiting {
                    assignments::wake(
                        self.store.as_mut(),
                        board,
                        writer.clone(),
                        now,
                        id,
                        WakeTo::Running,
                    )?;
                }
                assignments::ensure_running(self.store.as_mut(), board, writer.clone(), now, id)?;
                assignments::wait(
                    self.store.as_mut(),
                    board,
                    writer,
                    now,
                    id,
                    WaitOn::Person { who: who.clone() },
                    None,
                    Some(assignments::CHECK_AGAIN),
                )?;
            }
            OutsideKind::ReviewApproved { .. } => {
                if waiting {
                    assignments::wake(
                        self.store.as_mut(),
                        board,
                        writer,
                        now,
                        id,
                        WakeTo::Running,
                    )?;
                } else {
                    assignments::ensure_running(self.store.as_mut(), board, writer, now, id)?;
                }
            }
            OutsideKind::Merged { sha, .. } => {
                let Some(branch) = self.folder_for(board, id).map(|folder| folder.branch) else {
                    return Ok(());
                };
                let landed = Change::Merge {
                    card: id,
                    folder: event.folder.clone(),
                    branch,
                    sha: sha.clone(),
                };
                if !board.entries.iter().any(|entry| entry.change == landed) {
                    cards::write(
                        self.store.as_mut(),
                        &mut board.graph,
                        Writer::Person,
                        now,
                        landed,
                    )?;
                }
            }
            OutsideKind::Closed { why, .. } => {
                let why = cut(why, LIMITS.text_bytes);
                if waiting {
                    assignments::wake(self.store.as_mut(), board, writer, now, id, WakeTo::Failed)?;
                } else if board.assignments.assignment(id).is_some_and(|assignment| {
                    matches!(
                        assignment.state(),
                        AssignmentState::Claimed | AssignmentState::Running
                    )
                }) {
                    assignments::end(self.store.as_mut(), board, writer, now, id, false)?;
                }
                let _ = fail(&why);
            }
        }
        Ok(())
    }

    fn intent(&mut self, intent: Intent) -> Result<View, Failed> {
        let now = self.clock.now();
        match intent {
            Intent::Show { view } => self.view(&view),
            Intent::NewCard {
                what,
                doer,
                waits_on,
                request,
            } => {
                let known = self
                    .requests
                    .iter()
                    .find(|(key, _)| *key == request)
                    .map(|&(_, n)| n);
                let number = match known {
                    Some(number) => number,
                    None => {
                        let character = self.settings.character.clone();
                        let number = cards::add(
                            self.store.as_mut(),
                            now,
                            &what,
                            doer,
                            &character,
                            &waits_on,
                        )?;
                        // A card the core has just made holds nothing in memory
                        // and has no session to read, so the core meets it now
                        // rather than reading for an ask it cannot have.
                        self.cards.insert(number, CardState::default());
                        // A new card starts with the scripts of the newest
                        // card that has any, for the person to change.
                        let board = cards::load(self.store.as_ref())?;
                        if let Some(scripts) = cards::latest_scripts(&board, number) {
                            cards::set_scripts(self.store.as_mut(), now, number, scripts)?;
                        }
                        if self.requests.len() == REQUESTS_KEPT {
                            self.requests.pop_front();
                        }
                        self.requests.push_back((request, number));
                        number
                    }
                };
                if let Ok(board) = cards::load(self.store.as_ref()) {
                    let entries = self.attention_entries(&board);
                    self.notice_transition(&entries);
                }
                Ok(View::Go {
                    view: ViewRef::Card { number },
                })
            }
            Intent::Move { card, action } => {
                if action == Action::Accept {
                    self.land(card)?;
                }
                cards::act(self.store.as_mut(), now, card, action)?;
                if action == Action::Withdraw
                    && let Err(err) = self.source.discard(card)
                {
                    // The move stands either way; the scratch area stays.
                    self.fault(
                        Part::Source,
                        Some(card),
                        &format!("the scratch area could not be deleted: {err}"),
                    );
                }
                if action == Action::Withdraw {
                    self.stop_card_maker(card);
                    self.card_mut(card).notes = Notes::default();
                    self.write_notes(card);
                }
                if action == Action::Withdraw && self.run(card).is_some() {
                    // The host answers with a settled record.
                    self.tell_host(
                        Some(card),
                        &ToHost::Stop {
                            run: runs::run_id(card),
                        },
                    );
                }
                self.view(&ViewRef::Card { number: card })
            }
            Intent::SetScripts { card, scripts } => {
                let scripts = cards::scripts_from(&scripts)?;
                cards::set_scripts(self.store.as_mut(), now, card, scripts)?;
                self.view(&ViewRef::Card { number: card })
            }
            Intent::Answer {
                card,
                text,
                request,
            } => self.answer_doer(card, &text, request),
            Intent::Retry { card } => self.retry(card, now),
            Intent::Later { card } => {
                cards::later(self.store.as_mut(), now, card)?;
                self.view(&ViewRef::Home)
            }
            Intent::Report { card, result } => {
                cards::report(self.store.as_mut(), now, card, &result)?;
                self.view(&ViewRef::Card { number: card })
            }
            Intent::Decide {
                card,
                ask,
                decision,
            } => {
                self.decide(card, &ask, decision)?;
                self.view(&ViewRef::Card { number: card })
            }
            Intent::Stop { card } => {
                if self.run(card).is_none() {
                    return Err(failed(
                        ErrorKind::Refused,
                        "no character is at work on this card",
                    ));
                }
                let stop = ToHost::Stop {
                    run: runs::run_id(card),
                };
                if !self.tell_host(Some(card), &stop) {
                    return Err(failed(ErrorKind::Refused, "the model host is gone"));
                }
                self.view(&ViewRef::Card { number: card })
            }
            Intent::Explain { card } => {
                self.explain(card)?;
                self.view(&ViewRef::Card { number: card })
            }
            Intent::Advise => {
                let board = cards::load(self.store.as_ref())?;
                Ok(View::Advice(self.advice(&board)))
            }
            Intent::Say {
                card,
                text,
                request,
            } => self.say(card, &text, request, now),
            Intent::PickDoer { card, doer } => {
                self.pick_doer(card, doer)?;
                self.view(&ViewRef::Card { number: card })
            }
            Intent::Settings { op } => self.settings(op),
            Intent::SendToWeave { card, weave } => {
                self.send_to_weave(card, &weave, now)?;
                self.view(&ViewRef::Card { number: card })
            }
            Intent::AddDraft { card } => {
                self.add_draft(card, now)?;
                self.view(&ViewRef::Card { number: card })
            }
            Intent::FromThread {
                account,
                id,
                request,
            } => self.draft_from_thread(&account, &id, request, now),
        }
    }

    /// Sends a run's start to the host. A host that takes no record is gone,
    /// and its runs with it.
    fn send_run(
        &mut self,
        card: u64,
        run: &ToHost,
        now: SystemTime,
        about: context::Told,
    ) -> Result<(), Failed> {
        if self.tell_run(card, run, now, about) {
            Ok(())
        } else {
            Err(failed(ErrorKind::Refused, "the model host took no record"))
        }
    }

    /// Adds a host's entry to a card's session, as the views to show.
    fn keep_entry(&mut self, card: u64, entry: &serde_json::Value) -> Vec<View> {
        match sessions::append(self.files.as_mut(), &self.settings.data, card, entry) {
            Ok(()) => vec![View::Changed],
            Err(err) => {
                self.fault(
                    Part::Session,
                    Some(card),
                    &format!("an entry could not be written to the session: {err}"),
                );
                vec![View::Failed(failed(
                    ErrorKind::BrokenStore,
                    &err.to_string(),
                ))]
            }
        }
    }

    /// The card, when it is a draft.
    fn draft_card(&self, card: u64) -> Result<cards::Board, Failed> {
        let board = cards::load(self.store.as_ref())?;
        match board.graph.task(TaskId::numbered(card)) {
            None => Err(failed(ErrorKind::NoSuchCard, &card.to_string())),
            Some(task) if task.commitment().state() == State::Draft => Ok(board),
            Some(_) => Err(failed(ErrorKind::Refused, "the card is not a draft")),
        }
    }

    /// The board and a card's id, or the failure that says there is no such
    /// card.
    fn board_of(&self, card: u64) -> Result<(Board, TaskId), Failed> {
        let board = cards::load(self.store.as_ref())?;
        let id = TaskId::numbered(card);
        if board.graph.task(id).is_none() {
            return Err(failed(ErrorKind::NoSuchCard, &card.to_string()));
        }
        Ok((board, id))
    }

    /// Tries a failed card's work again as a new card, since a released card
    /// has ended and no move reopens it. The failed card stays
    /// as the record of the try.
    fn retry(&mut self, card: u64, now: std::time::SystemTime) -> Result<View, Failed> {
        let (board, id) = self.board_of(card)?;
        let Some(task) = board.graph.task(id) else {
            return Err(failed(ErrorKind::NoSuchCard, &card.to_string()));
        };
        if task.commitment().state() != State::Released {
            return Err(failed(
                ErrorKind::Refused,
                "the card did not end in a released try",
            ));
        }
        let what = task.what().as_str().to_owned();
        let doer = task.doer().clone();
        let brief = task.brief().to_owned();
        let needs = task.needs().to_vec();
        let parent = board.graph.larger(id);
        let number = cards::add_like(
            self.store.as_mut(),
            now,
            &what,
            doer,
            &brief,
            &needs,
            parent,
        )?;
        // The try goes the way the failed card went.
        if let Some(weave) = self.first_weave(id)? {
            first::keep(self.store.as_mut(), TaskId::numbered(number), Some(&weave))
                .map_err(|err| failed(ErrorKind::BrokenStore, &err.to_string()))?;
        }
        // A card the core has just made has no session to read for an ask.
        self.cards.insert(number, CardState::default());
        // A character's card starts at once where one may; the scheduler takes
        // it otherwise, and a card with no doer waits for the person.
        if self.has_a_character() {
            let mut board = cards::load(self.store.as_ref())?;
            let tried = TaskId::numbered(number);
            if self.has_room() && self.is_the_characters_to_start(&board, tried) {
                drop(self.start(&mut board, tried));
            }
        }
        if let Ok(board) = cards::load(self.store.as_ref()) {
            let entries = self.attention_entries(&board);
            self.notice_transition(&entries);
        }
        Ok(View::Go {
            view: ViewRef::Card { number },
        })
    }

    /// Answers the question a card's character stopped on, and starts the
    /// character again with the answer. The question and the
    /// answer go into the run's first message, so a run that asks again keeps
    /// what it was told.
    fn answer_doer(&mut self, card: u64, text: &str, request: String) -> Result<View, Failed> {
        if self
            .requests
            .iter()
            .any(|(key, at)| key == &request && *at == card)
        {
            return Ok(View::Go {
                view: ViewRef::Card { number: card },
            });
        }
        if let Ok((board, id)) = self.board_of(card)
            && let Some(sent) = crate::weaves::returned(&board.entries, &board.assignments, id)
        {
            return self.answer_record(board, id, &sent, text, request);
        }
        self.answer_card(card, text, request)
    }

    /// Sends the person's answer to the record that came back: exactly one
    /// patch of that record, and never a second record (`WEAVE-answer`).
    /// After a patch that answers, the card waits on the same record again,
    /// with a `Work` wait whose first read is two seconds on
    /// (`WEAVE-ask-backoff`). A patch that fails leaves the card waiting on
    /// the person, with the answer and the reason in its view
    /// (`WEAVE-answer-failed`).
    fn answer_record(
        &mut self,
        mut board: Board,
        id: TaskId,
        sent: &crate::weaves::Sent,
        text: &str,
        request: String,
    ) -> Result<View, Failed> {
        let card = id.number();
        let body = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .weave(&sent.weave)
            .cloned();
        let patched = match body {
            Some(body) => crate::weaves::answer(self.weave.as_ref(), &body, &sent.record, text)
                .map(drop)
                .map_err(|err| format!("{}: {}", err.reason(), err.text())),
            None => Err(format!("no weave has the id {}", sent.weave)),
        };
        if let Err(why) = patched {
            let shown = &mut self.card_mut(card).record;
            shown.answer = Some(text.to_owned());
            shown.trouble = Some(cut(&why, LIMITS.text_bytes));
            return self.view(&ViewRef::Card { number: card });
        }
        let writer = assignments::writer_for(&board, id);
        let now = self.clock.now();
        assignments::wake(
            self.store.as_mut(),
            &mut board,
            writer.clone(),
            now,
            id,
            WakeTo::Running,
        )?;
        assignments::wait(
            self.store.as_mut(),
            &mut board,
            writer,
            now,
            id,
            crate::weaves::wait_on(sent),
            None,
            Some(crate::weaves::FIRST_CHECK),
        )?;
        // The record is on its way again: the view keeps the state it was
        // last seen in until the next read, and no longer its fields. The
        // kept reading goes: the record no longer rests
        // (`WEAVE-record-kept`).
        self.forget_reading(id);
        let shown = &mut self.card_mut(card).record;
        shown.answer = None;
        shown.trouble = None;
        self.remember(request, card);
        let entries = self.attention_entries(&board);
        self.notice_transition(&entries);
        self.view(&ViewRef::Card { number: card })
    }

    /// Lets go of the reading kept for a card, since its record is on its
    /// way again or the card was sent as a new one (`WEAVE-record-kept`). A
    /// store that refuses is a fault on the card.
    fn forget_reading(&mut self, id: TaskId) {
        if let Err(err) = crate::weaves::forget(self.store.as_mut(), id) {
            self.fault(
                Part::Run,
                Some(id.number()),
                &format!("the reading kept for the card was not let go: {err}"),
            );
        }
    }

    /// Records the answer and starts the character again, once the question
    /// and the answer are in the session.
    fn answer_card(&mut self, card: u64, text: &str, request: String) -> Result<View, Failed> {
        self.resume_ask(card);
        let Some(question) = self.card(card).and_then(|state| state.asked.clone()) else {
            return Err(failed(
                ErrorKind::Refused,
                "the card's character asks nothing",
            ));
        };
        if self.run(card).is_some() {
            return Err(failed(
                ErrorKind::Refused,
                "the card's character is already at work",
            ));
        }
        if !self.has_a_character() {
            return Err(failed(ErrorKind::NoModel, "no character is set"));
        }
        if !self.has_room() {
            return Err(failed(
                ErrorKind::Refused,
                "too many characters are at work on other cards",
            ));
        }
        self.card_mut(card).asked = None;
        let mut board = match cards::load(self.store.as_ref()) {
            Ok(board) => board,
            Err(broken) => {
                self.card_mut(card).asked = Some(question);
                return Err(broken);
            }
        };
        // The answer goes into the session as its own line, after the
        // question, so a later reader and a later run both have it. The run
        // that goes on reads it there.
        if let Err(broken) = self.write_answer(card, text) {
            // The answer could not be recorded, so the question stands and the
            // person may answer again.
            self.card_mut(card).asked = Some(question);
            return Err(broken);
        }
        let id = TaskId::numbered(card);
        // The answer stands recorded, so the ask is over even when the run
        // cannot begin: the card starts when it can, and its first message
        // keeps what was said.
        self.start_with(&mut board, id, Going::FromAnAnswer, None)?;
        self.remember(request, card);
        self.view(&ViewRef::Card { number: card })
    }

    /// The card an idempotency key already made, if it made one.
    fn already_made(&self, request: &str) -> Option<u64> {
        self.requests
            .iter()
            .find(|(key, _)| key == request)
            .map(|&(_, number)| number)
    }

    /// Remembers that a request key made a card, so a second intent under the
    /// same key does nothing.
    fn remember(&mut self, request: String, number: u64) {
        if self.requests.len() == REQUESTS_KEPT {
            self.requests.pop_front();
        }
        self.requests.push_back((request, number));
    }

    /// The person says something to the card maker: on a new card, or on a
    /// draft. Saying it twice under one key does it once.
    fn say(
        &mut self,
        card: Option<u64>,
        text: &str,
        request: String,
        now: std::time::SystemTime,
    ) -> Result<View, Failed> {
        if let Some(number) = self.already_made(&request) {
            return Ok(View::Go {
                view: ViewRef::Card { number },
            });
        }
        let number = match card {
            Some(number) => {
                self.draft_card(number)?;
                self.start_card_maker(number, text)?;
                number
            }
            None => {
                let number = cards::draft(self.store.as_mut(), now, text)?;
                // A card the core has just made has no session to read.
                self.cards.insert(number, CardState::default());
                // The card stands whether or not the card maker could start:
                // with no model, or a host that is down, the person still
                // picks a doer and adds it (`C-ai-optional`), or says more.
                drop(self.start_card_maker(number, text));
                number
            }
        };
        self.remember(request, number);
        Ok(View::Go {
            view: ViewRef::Card { number },
        })
    }

    /// Makes a draft card from one email thread: the thread's messages become
    /// the card maker's prompt, and the card stands as a draft the person edits
    /// and adds. Asking twice under one key makes one card.
    fn draft_from_thread(
        &mut self,
        account: &str,
        id: &str,
        request: String,
        now: std::time::SystemTime,
    ) -> Result<View, Failed> {
        if let Some(number) = self.already_made(&request) {
            return Ok(View::Go {
                view: ViewRef::Card { number },
            });
        }
        let mailbox = self.mailbox_of(account)?;
        let thread = self.mail.thread(&mailbox, id).map_err(|text| {
            failed(
                ErrorKind::MailFailed,
                &format!("the mailbox {}: {text}", mailbox.label),
            )
        })?;
        let title = if thread.subject.trim().is_empty() {
            String::from("Email thread")
        } else {
            thread.subject.clone()
        };
        let number = cards::draft(self.store.as_mut(), now, &title)?;
        // A card the core has just made has no session to read.
        let last = thread
            .messages
            .last()
            .map_or_else(String::new, |message| message.id.clone());
        let mut state = CardState::default();
        state.notes.thread = Some(crate::drafts::ThreadRef {
            account: account.to_owned(),
            id: id.to_owned(),
            last,
        });
        self.cards.insert(number, state);
        self.write_notes(number);
        // The card stands whether or not the card maker could start: with no
        // model, or a host that is down, the person still edits and adds it.
        drop(self.start_card_maker(number, &crate::mail::prompt_for(&thread)));
        self.remember(request, number);
        Ok(View::Go {
            view: ViewRef::Card { number },
        })
    }

    /// The card maker's start refused before its first step, or none: the
    /// three checks that only read, in the order [`Core::start_card_maker`]
    /// makes them. It changes nothing, so the program's trace can ask it.
    fn card_maker_refusal(&self, card: u64) -> Option<Failed> {
        if self.role_model(Role::CardMaker).is_none() {
            return Some(failed(ErrorKind::NoModel, "no character is set"));
        }
        if self
            .card(card)
            .is_some_and(|state| state.drafting.is_some())
        {
            return Some(failed(
                ErrorKind::Refused,
                "the card maker is working on this card already",
            ));
        }
        if self.drafting_count() >= DRAFTS_MOST {
            return Some(failed(ErrorKind::Refused, "too many card makers run now"));
        }
        None
    }

    /// Every weave that may be offered to a card: the registry's, each without
    /// a fault.
    fn sound_weaves(&self) -> Vec<crate::resources::WeaveBody> {
        let registry = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        registry
            .weaves()
            .iter()
            .filter(|weave| registry.weave_fault(&weave.id).is_none())
            .cloned()
            .collect()
    }

    /// What a card maker's start on `card` would read, branch by branch, for
    /// the program's log. A reading only: no run is sent and nothing changes.
    #[must_use]
    pub fn card_maker_trace(&self, card: u64) -> CardMakerTrace {
        let (assigned, characters, characters_enabled, character, enabled) = {
            let registry = self
                .settings
                .registry
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let character = registry.character_for(Role::CardMaker);
            (
                registry.roles().get(Role::CardMaker).map(str::to_owned),
                registry.characters().len(),
                registry
                    .characters()
                    .iter()
                    .filter(|one| one.enabled)
                    .count(),
                character.map(|one| one.name.clone()),
                character.map(|one| one.enabled),
            )
        };
        let words = |model: &Model| format!("{}/{}", model.provider, model.model);
        let id = TaskId::numbered(card);
        let first_weave = self
            .first_weave(id)
            .map_err(|err| format!("{:?}: {}", err.error, err.text));
        let entries = sessions::entries(self.files.as_ref(), &self.settings.data, card)
            .map(|all| all.len())
            .map_err(|err| err.to_string());
        let draft_system_bytes = cards::load(self.store.as_ref()).ok().map(|board| {
            let weaves = first::offers(self.weave.as_ref(), &self.sound_weaves());
            context::draft_system(
                &board.graph,
                id,
                &self.doers(),
                &weaves,
                first_weave.as_ref().ok().and_then(Option::as_deref),
            )
            .len()
        });
        CardMakerTrace {
            card,
            role: Role::CardMaker.name(),
            role_assigned: assigned,
            role_character: character,
            role_character_enabled: enabled,
            characters,
            characters_enabled,
            role_model: self.role_model(Role::CardMaker).as_ref().map(words),
            settings_model: self.settings.model.as_ref().map(words),
            card_known: self.card(card).is_some(),
            drafting_already: self
                .card(card)
                .is_some_and(|state| state.drafting.is_some()),
            drafting_count: self.drafting_count(),
            drafts_most: DRAFTS_MOST,
            refusal: self
                .card_maker_refusal(card)
                .map(|err| format!("{:?}: {}", err.error, err.text)),
            first_weave,
            entries,
            draft_system_bytes,
        }
    }

    /// Starts a run of the card maker on a draft card's session, with the
    /// person's words as the prompt and the session as the history.
    fn start_card_maker(&mut self, card: u64, said: &str) -> Result<(), Failed> {
        let Some(model) = self.role_model(Role::CardMaker) else {
            return Err(failed(ErrorKind::NoModel, "no character is set"));
        };
        if let Some(refusal) = self.card_maker_refusal(card) {
            return Err(refusal);
        }
        let board = cards::load(self.store.as_ref())?;
        if let Err(err) = self.source.open(card) {
            return Err(failed(
                ErrorKind::BrokenStore,
                &format!("the scratch area of card {card}: {err}"),
            ));
        }
        let entries = sessions::entries(self.files.as_ref(), &self.settings.data, card)
            .map_err(|err| failed(ErrorKind::BrokenStore, &err.to_string()))?;
        let id = TaskId::numbered(card);
        let first = self.first_weave(id)?;
        let sound = self.sound_weaves();
        let weaves = first::offers(self.weave.as_ref(), &sound);
        let maker = self.role_character(Role::CardMaker);
        let run = ToHost::Run {
            run: runs::draft_id(card),
            cwd: self.settings.folder.display().to_string(),
            system: {
                let draft = context::draft_system(
                    &board.graph,
                    id,
                    &self.doers(),
                    &weaves,
                    first.as_deref(),
                );
                match &maker {
                    Some(one) => format!("{draft}\n\n{}", one.prompt.trim()),
                    None => draft,
                }
            },
            prompt: said.to_owned(),
            model,
            tools: vec![
                Tool::Draft,
                Tool::Parts,
                Tool::Ask,
                Tool::Ready,
                Tool::Read,
                Tool::Ls,
                Tool::Find,
                Tool::Grep,
            ],
            entries,
        };
        let about = context::Told {
            name: maker.map(|one| one.name),
            tools: true,
            ..context::Told::of(Role::CardMaker)
        };
        self.send_run(card, &run, self.clock.now(), about)?;
        let state = self.card_mut(card);
        state.drafting = Some(Drafting {
            said: said.to_owned(),
            requests: 0,
            read: false,
            weaves: weaves.into_iter().map(|weave| weave.id).collect(),
            last: false,
            bound: false,
            ended: false,
        });
        // What the person says answers the open question, and the card
        // maker says again when it has enough.
        state.notes.asking = None;
        state.notes.ready = false;
        self.write_notes(card);
        Ok(())
    }

    /// Stops the card maker on a card, when one is at work. The host answers
    /// with a settled record.
    fn stop_card_maker(&mut self, card: u64) {
        if self
            .card(card)
            .is_some_and(|state| state.drafting.is_some())
        {
            let _ = self.tell_host(
                Some(card),
                &ToHost::Stop {
                    run: runs::draft_id(card),
                },
            );
        }
    }

    fn pick_doer(&mut self, card: u64, pick: DoerPick) -> Result<(), Failed> {
        self.draft_card(card)?;
        if !drafts::is_known(&pick, &self.doers()) {
            return Err(failed(ErrorKind::Refused, "no such doer"));
        }
        self.card_mut(card).notes.picked = Some(pick);
        self.write_notes(card);
        Ok(())
    }

    /// The weaves a card can be sent to: every weave the person has added,
    /// in the registry's order, by id and name (`WEAVE-send-intent`).
    fn weave_choices(&self) -> Vec<thread_flow_protocol::WeaveChoice> {
        self.settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .weaves()
            .iter()
            .map(|weave| thread_flow_protocol::WeaveChoice {
                id: weave.id.clone(),
                name: weave.name.clone(),
            })
            .collect()
    }

    /// Sends a card's words down to a weave: one post to the weave's start,
    /// under the key of this send, and then the card's assignment waits,
    /// its wait naming the weave and the record (`WEAVE-send`,
    /// `WEAVE-send-intent`, `WEAVE-wait`). Nothing is written before the
    /// post answers, so
    /// a post that fails leaves the card as it stood, and the failure is a
    /// fault among the card's faults that names the reason
    /// (`WEAVE-send-failed`).
    fn send_to_weave(
        &mut self,
        card: u64,
        weave: &str,
        now: std::time::SystemTime,
    ) -> Result<(), Failed> {
        let (mut board, id) = self.board_of(card)?;
        let statement = board
            .graph
            .task(id)
            .map(|task| first::statement(task.what().as_str(), task.brief()))
            .unwrap_or_default();
        let body = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .weave(weave)
            .cloned();
        let Some(body) = body else {
            return Err(failed(
                ErrorKind::Refused,
                &cut(&format!("no weave has the id {weave}"), LIMITS.text_bytes),
            ));
        };
        if board.assignments.wait(id).is_some() {
            return Err(failed(
                ErrorKind::Refused,
                &format!("card {card} waits already"),
            ));
        }
        if self.run(card).is_some() {
            return Err(failed(
                ErrorKind::Refused,
                "the card's character is at work",
            ));
        }
        let nth = crate::weaves::nth_send(&board.entries, id);
        let sent = match crate::weaves::send(self.weave.as_ref(), &body, id, nth, &statement) {
            Ok(sent) => sent,
            Err(err) => {
                let text = format!(
                    "card {card} was not sent to the weave {}: {}: {}",
                    body.id,
                    err.reason(),
                    err.text()
                );
                self.fault(Part::Run, Some(card), &text);
                return Err(failed(ErrorKind::Refused, &cut(&text, LIMITS.text_bytes)));
            }
        };
        // The card is a new record now: the reading kept of the one before
        // goes (`WEAVE-record-kept`).
        self.forget_reading(id);
        // The wait is what keeps the two ids: its name holds them, and it
        // has a next check, when the record is first read (`WEAVE-wait`).
        let writer = assignments::writer_for(&board, id);
        assignments::ensure_running(self.store.as_mut(), &mut board, writer.clone(), now, id)?;
        assignments::wait(
            self.store.as_mut(),
            &mut board,
            writer,
            now,
            id,
            crate::weaves::wait_on(&sent),
            None,
            Some(crate::weaves::FIRST_CHECK),
        )
    }

    /// The person agrees the read-back: the doer chosen goes in, then the
    /// requester's ask, so the card is requested and the scheduler may start
    /// a character on it. A card maker still at work is stopped first.
    fn add_draft(&mut self, card: u64, now: std::time::SystemTime) -> Result<(), Failed> {
        let mut board = self.draft_card(card)?;
        let id = TaskId::numbered(card);
        let picked = self.card(card).and_then(|state| state.notes.picked.clone());
        let doer = drafts::doer_to_give(&board.graph, id, &self.doers(), picked.as_ref());
        let parts = self.card(card).map(|state| state.notes.parts.clone());
        let give = Change::GiveTo { task: id, doer };
        cards::write(
            self.store.as_mut(),
            &mut board.graph,
            Writer::Person,
            now,
            give,
        )?;
        let ask = Change::Make {
            task: id,
            by: Party::Requester,
            mv: Move::Ask,
        };
        cards::write(
            self.store.as_mut(),
            &mut board.graph,
            Writer::Person,
            now,
            ask,
        )?;
        if let Some(parts) = parts.filter(|parts| !parts.is_empty()) {
            let doers = self.doers();
            cards::fan_out(self.store.as_mut(), now, id, &parts, &doers)?;
        }
        self.stop_card_maker(card);
        // The card's thread and sends outlive the draft: the character answers
        // in the thread the card came from.
        let thread = self.card(card).and_then(|state| state.notes.thread.clone());
        let sent = self
            .card(card)
            .map(|state| state.notes.sent.clone())
            .unwrap_or_default();
        self.card_mut(card).notes = Notes {
            thread,
            sent,
            ..Notes::default()
        };
        self.write_notes(card);
        Ok(())
    }

    /// Starts a run with no tools that explains a card, beside the card's
    /// character. The run's end writes the explanation into the card's session.
    fn explain(&mut self, card: u64) -> Result<(), Failed> {
        let Some(model) = self.role_model(Role::Explainer) else {
            return Err(failed(ErrorKind::NoModel, "no character is set"));
        };
        let board = cards::load(self.store.as_ref())?;
        let id = TaskId::numbered(card);
        if board.graph.task(id).is_none() {
            return Err(failed(ErrorKind::NoSuchCard, &card.to_string()));
        }
        if self
            .card(card)
            .is_some_and(|state| state.explaining.is_some() || state.advising.is_some())
        {
            return Err(failed(
                ErrorKind::Refused,
                "the card is being explained or advised already",
            ));
        }
        if self.explaining_count() >= EXPLAINS_MOST {
            return Err(failed(ErrorKind::Refused, "too many explanations run now"));
        }
        let entries = sessions::entries(self.files.as_ref(), &self.settings.data, card)
            .map_err(|err| failed(ErrorKind::BrokenStore, &err.to_string()))?;
        let (log, _) = sessions::log(&entries, context::EXPLAIN_LOG_LINES);
        let run = ToHost::Run {
            run: runs::explain_id(card),
            cwd: self.settings.folder.display().to_string(),
            system: context::explain_system(),
            prompt: context::explain_prompt(&board.graph, id, &log),
            model,
            tools: Vec::new(),
            entries: Vec::new(),
        };
        self.send_run(
            card,
            &run,
            self.clock.now(),
            context::Told::of(Role::Explainer),
        )?;
        self.card_mut(card).explaining = Some(0);
        Ok(())
    }

    /// Writes what a settled explanation says into its card's session.
    fn explained(&mut self, card: u64, ending: &Ending) -> Vec<View> {
        let text = match ending {
            Ending::Done { text } => cut(text.trim(), LIMITS.text_bytes),
            Ending::Failed { text } => {
                return vec![View::Changed, explain_failed(text)];
            }
            Ending::Stopped => return vec![View::Changed],
        };
        if text.is_empty() {
            return vec![View::Changed, explain_failed("the model gave no answer")];
        }
        let written = sessions::explanation(
            self.files.as_mut(),
            &self.settings.data,
            card,
            &self.settings.folder.display().to_string(),
            &text,
            self.clock.now(),
        );
        match written {
            Ok(()) => vec![View::Changed],
            Err(err) => vec![
                View::Changed,
                View::Failed(failed(ErrorKind::BrokenStore, &err.to_string())),
            ],
        }
    }

    fn view(&mut self, view: &ViewRef) -> Result<View, Failed> {
        if *view == ViewRef::Help {
            // The help shows no card, so a broken store does not stop it.
            return Ok(self.help());
        }
        let mut board = cards::load(self.store.as_ref())?;
        if *view == ViewRef::Roster {
            // The roster shows the round it is looking at, so dispatch runs
            // before the snapshot is built.
            if let Err(broken) = self.dispatch_over(&mut board) {
                self.fault(Part::Run, None, &broken.text);
            }
        }
        // What each card waits on comes back from its session before any view
        // reads the card's state.
        self.resume_asks(&board);
        Ok(match view {
            ViewRef::Home | ViewRef::List => {
                let mut list = cards::list(
                    &board,
                    &|id| self.run_state(&board, id),
                    self.board_now(&board),
                );
                list.attention = self.attention(&board);
                list.advice = self.advice(&board);
                View::List(list)
            }
            ViewRef::Card { number } => {
                self.ensure_outside();
                let id = TaskId::numbered(*number);
                let entries = sessions::entries(self.files.as_ref(), &self.settings.data, *number)
                    .map_err(|err| failed(ErrorKind::BrokenStore, &err.to_string()))?;
                let (log, log_more) = sessions::log(&entries, LIMITS.log_lines);
                let proposals = self
                    .run(*number)
                    .map(|run| run.pending.iter().map(Pending::proposal).collect())
                    .unwrap_or_default();
                let session = Session {
                    run: Some(self.run_state(&board, id)),
                    asked: self.card(*number).and_then(|state| state.asked.clone()),
                    partial: self.card(*number).and_then(|state| state.partial.clone()),
                    proposals,
                    log,
                    log_more,
                    explaining: self
                        .card(*number)
                        .is_some_and(|state| state.explaining.is_some()),
                    waiting: board.assignments.wait(id).is_some(),
                    last_event: self.outside.last(*number),
                    draft: board
                        .graph
                        .task(id)
                        .filter(|task| task.commitment().state() == State::Draft)
                        .map(|_| {
                            drafts::view(
                                &board.graph,
                                id,
                                &self.doers(),
                                &self
                                    .card(*number)
                                    .map(|state| state.notes.clone())
                                    .unwrap_or_default(),
                                self.card(*number)
                                    .is_some_and(|state| state.drafting.is_some()),
                            )
                        }),
                };
                let mut card = cards::card(&board, *number, session, self.board_now(&board))?;
                card.attention = self.attention(&board);
                if let Some((branch, head)) = self.card_place(&board, *number) {
                    card.branch = Some(branch);
                    card.head = Some(head);
                }
                let shown = self
                    .card(*number)
                    .map(|state| state.record.clone())
                    .unwrap_or_default();
                let asks =
                    crate::weaves::returned(&board.entries, &board.assignments, id).is_some();
                let waited = crate::weaves::waited(&board.assignments, id);
                card.weave = crate::weaves::last_sent(&board.entries, id).map(|sent| {
                    let waits = waited.as_ref() == Some(&sent);
                    let kept = crate::weaves::reading(self.store.as_ref(), id, &sent);
                    record_view(sent, shown, kept, asks, waits)
                });
                card.weaves = self.weave_choices();
                card.first = self.first_view(&board, id)?;
                card.change = self.card_change(&board, id);
                View::Card(Box::new(card))
            }
            ViewRef::New => {
                let mut form = cards::new_view(&board, self.character_state());
                form.attention = self.attention(&board);
                View::New(form)
            }
            ViewRef::Settings => View::Settings(self.settings_view(&board)),
            ViewRef::Roster => {
                let running: Vec<TaskId> = self
                    .cards
                    .iter()
                    .filter(|(_, state)| state.run.is_some())
                    .map(|(card, _)| TaskId::numbered(*card))
                    .collect();
                let attention = self.attention(&board);
                View::Roster(dispatch::roster(&board, &self.doers(), &running, attention))
            }
            ViewRef::Inbox => View::Inbox(self.inbox(&mut board)?),
            ViewRef::Thread { account, id } => View::Thread(Box::new(self.thread(account, id)?)),
            ViewRef::Weave { id } => View::Weave(Box::new(self.weave_view(id)?)),
            ViewRef::Status => {
                let mut status = cards::status(
                    &board,
                    &|id| self.run_state(&board, id),
                    &|id| self.last_run_failed(id.number()),
                    self.faults.iter().rev().cloned().collect(),
                    self.clock.now(),
                );
                status.attention = self.attention(&board);
                View::Status(status)
            }
            ViewRef::Help => self.help(),
        })
    }

    /// Every enabled mailbox's threads, latest first, with the mailboxes the
    /// Settings view lists.
    fn inbox(&mut self, board: &mut cards::Board) -> Result<InboxView, Failed> {
        let attention = self.attention(board);
        let registry = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mailboxes = crate::settings::view(&registry, attention.clone()).mailboxes;
        let enabled: Vec<MailAccount> = registry
            .mailboxes()
            .iter()
            .filter(|one| one.enabled)
            .cloned()
            .collect();
        drop(registry);
        let mut threads = Vec::new();
        for account in &enabled {
            let listed = self.mail.threads(account).map_err(|text| {
                failed(
                    ErrorKind::MailFailed,
                    &format!("the mailbox {}: {text}", account.label),
                )
            })?;
            for thread in listed {
                threads.push(InboxRow {
                    account: account.id.clone(),
                    id: thread.id,
                    subject: thread.subject,
                    participants: thread.participants,
                    at: thread.at,
                    messages: thread.messages,
                    unread: thread.unread,
                });
            }
        }
        threads.sort_by(|a, b| b.at.cmp(&a.at));
        self.match_replies(board)?;
        Ok(InboxView {
            mailboxes,
            threads,
            attention,
        })
    }

    /// Looks for a reply to each send the cards keep, and starts the character
    /// again on each card a reply answers (`specs/07-channels.md`, section 2.5).
    fn match_replies(&mut self, board: &mut cards::Board) -> Result<(), Failed> {
        for id in board.graph.ids() {
            let card = id.number();
            let Some(state) = self.card(card) else {
                continue;
            };
            let Some(thread) = state.notes.thread.clone() else {
                continue;
            };
            let waiting: Vec<SentRef> = state
                .notes
                .sent
                .iter()
                .filter(|sent| sent.replied.is_none())
                .cloned()
                .collect();
            if waiting.is_empty() {
                continue;
            }
            let Ok(mailbox) = self.mailbox_of(&thread.account) else {
                continue;
            };
            let Ok(read) = self.mail.thread(&mailbox, &thread.id) else {
                continue;
            };
            for message in read.messages {
                let Some(sent) = waiting
                    .iter()
                    .find(|sent| message.references.contains(&sent.message_id))
                else {
                    continue;
                };
                let state = self.card_mut(card);
                if let Some(send) = state
                    .notes
                    .sent
                    .iter_mut()
                    .find(|send| send.message_id == sent.message_id)
                {
                    send.replied = Some(message.id.clone());
                }
                self.write_notes(card);
                // The reply wakes the card's one wait (`ASG-wake`), so the wait
                // and the reply are one mechanism, not two.
                if board.assignments.wait(id).is_some() {
                    let writer = assignments::writer_for(board, id);
                    let now = self.clock.now();
                    assignments::wake(
                        self.store.as_mut(),
                        board,
                        writer,
                        now,
                        id,
                        WakeTo::Running,
                    )?;
                }
                if self.run(card).is_none() {
                    let said = format!(
                        "A reply arrived in the thread:\n\nFrom: {}\nSubject: {}\n\n{}",
                        message.from, message.subject, message.body
                    );
                    drop(self.start_with(board, id, Going::On, Some(&said)));
                }
            }
        }
        Ok(())
    }

    /// One of the person's enabled mailboxes, or the failure that says it is
    /// missing or disabled.
    fn mailbox_of(&self, account: &str) -> Result<MailAccount, Failed> {
        self.settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .mailbox(account)
            .filter(|one| one.enabled)
            .cloned()
            .ok_or_else(|| {
                failed(
                    ErrorKind::MailFailed,
                    &format!("the mailbox {account} is missing or disabled"),
                )
            })
    }

    /// One thread of one mailbox, with every message.
    fn thread(&self, account: &str, id: &str) -> Result<ThreadView, Failed> {
        let mailbox = self.mailbox_of(account)?;
        let thread = self.mail.thread(&mailbox, id).map_err(|text| {
            failed(
                ErrorKind::MailFailed,
                &format!("the mailbox {}: {text}", mailbox.label),
            )
        })?;
        Ok(ThreadView {
            account: account.to_owned(),
            id: thread.id,
            subject: thread.subject,
            participants: thread.participants,
            messages: thread
                .messages
                .into_iter()
                .map(|message| ThreadMessageView {
                    id: message.id,
                    from: message.from,
                    to: message.to,
                    subject: message.subject,
                    at: message.at,
                    body: message.body,
                    attachments: message.attachments,
                })
                .collect(),
        })
    }

    /// One weave, as its running weave answers now (`WEAVE-view`). A weave
    /// the person has not added is a failure, not a view.
    fn weave_view(&self, id: &str) -> Result<thread_flow_protocol::WeaveView, Failed> {
        let registry = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let weave = registry
            .weave(id)
            .cloned()
            .ok_or_else(|| failed(ErrorKind::NoSuchWeave, &format!("there is no weave {id}")))?;
        let fault = registry.weave_fault(id).map(str::to_owned);
        drop(registry);
        Ok(thread_flow_protocol::WeaveView {
            fault,
            ..crate::weave_view::view(self.weave.as_ref(), &weave)
        })
    }

    /// Applies one Settings operation and sends the screen the new snapshot.
    fn settings(&mut self, op: SettingsOp) -> Result<View, Failed> {
        let now = self.clock.now();
        self.weaves_look = true;
        if let SettingsOp::RemoveFolder { id } = &op
            && let Some(card) = self.card_placed_in(id)?
        {
            return Err(failed(
                ErrorKind::SettingsFailed,
                &format!("the folder {id} holds the place of card {card} and cannot be removed"),
            ));
        }
        // A weave Thread Flow runs is not running when it is added, so its
        // file is read in place of the running weave's answer (`WEAVE-add`).
        if let SettingsOp::AddWeave { weave } = &op
            && weave.runs.is_some()
        {
            let body = crate::settings::weave_body(weave.clone());
            body.check()
                .and_then(|()| crate::weaves::read_file(self.files.as_ref(), &body))
                .map_err(|text| failed(ErrorKind::SettingsFailed, &text))?;
        }
        let registry = Arc::clone(&self.settings.registry);
        let mut registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(text) = crate::settings::apply(
            &mut registry,
            self.store.as_mut(),
            self.probe.as_ref(),
            self.mail.as_ref(),
            self.weave.as_ref(),
            op,
            now,
        ) {
            return Err(failed(ErrorKind::SettingsFailed, &text));
        }
        drop(registry);
        self.view(&ViewRef::Settings)
    }

    /// The first card that has a place in the folder `id`, which is what
    /// keeps the folder from being removed (`FOLD-remove`).
    fn card_placed_in(&self, id: &str) -> Result<Option<u64>, Failed> {
        let board = cards::load(self.store.as_ref())?;
        let cards = 0..board.added.len() as u64;
        Ok(cards
            .into_iter()
            .find(|card| self.forge.head(id, *card).is_ok()))
    }

    /// Every provider, template, character, and role, with the rail's rows.
    fn settings_view(&mut self, board: &cards::Board) -> SettingsView {
        let attention = self.attention(board);
        let registry = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        crate::settings::view(&registry, attention)
    }

    /// The advice of this wake. The order and the moves are derived every
    /// time; the sentence is kept between wakes, and a model is asked for it
    /// at most once per wake (`DEAL-one`, `DEAL-speech`).
    fn advice(&mut self, board: &cards::Board) -> AdviceView {
        let base = dealer::advice(board, self.board_now(board));
        // A wake is a change in what wants the person, not only in the rows
        // the advice happens to name. The attention set is part of the key so
        // a new wake may ask for a new sentence.
        let attention = self.attention(board);
        let key = serde_json::to_string(&(base.clone(), attention)).unwrap_or_default();
        if let Some(stored) = &self.advice
            && stored.key == key
        {
            return stored.view.clone();
        }
        self.advice = Some(StoredAdvice {
            key,
            view: base.clone(),
            speaking: false,
        });
        self.speak_advice(board, &base);
        self.advice
            .as_ref()
            .map(|stored| stored.view.clone())
            .unwrap_or(base)
    }

    /// Starts the one Explain-shaped call that puts the advice into words, on
    /// the top card, when the setting is on and the host is up.
    fn speak_advice(&mut self, board: &cards::Board, advice: &AdviceView) {
        if !self.settings.dealer_speaks
            || self.host_state == HostState::Down
            || self.advising.is_some()
        {
            return;
        }
        let Some(top) = advice.rows.first() else {
            return;
        };
        let card = top.card;
        let id = TaskId::numbered(card);
        if self
            .card(card)
            .is_some_and(|state| state.explaining.is_some() || state.advising.is_some())
        {
            return;
        }
        let Some(model) = self.role_model(Role::Dealer) else {
            return;
        };
        let run = ToHost::Run {
            run: runs::explain_id(card),
            cwd: self.settings.folder.display().to_string(),
            system: context::advice_system(),
            prompt: context::advice_prompt(&board.graph, id, advice),
            model,
            tools: Vec::new(),
            entries: Vec::new(),
        };
        if self.tell_run(
            card,
            &run,
            self.clock.now(),
            context::Told::of(Role::Dealer),
        ) {
            self.card_mut(card).advising = Some(0);
            let key = self
                .advice
                .as_ref()
                .map(|stored| stored.key.clone())
                .unwrap_or_default();
            self.advising = Some((card, key));
            if let Some(stored) = &mut self.advice {
                stored.speaking = true;
            }
        }
    }

    /// Keeps the sentence a settled advising run wrote beside the advice, and
    /// never lets it change the order, a move, or a rule (`DEAL-speech`).
    fn advised(&mut self, card: u64, ending: &Ending) -> Vec<View> {
        let asked = self.advising.take();
        if let Some((at, key)) = asked
            && at == card
            && let Some(stored) = &mut self.advice
            && stored.key == key
        {
            stored.speaking = false;
            if let Ending::Done { text } = ending {
                let text = cut(text.trim(), LIMITS.text_bytes);
                if !text.is_empty() {
                    stored.view.sentence = Some(text);
                }
            }
        }
        vec![View::Changed]
    }

    /// The attention set, before it is cut to a view.
    fn attention_entries(&self, board: &cards::Board) -> Vec<crate::attention::Entry> {
        let now = self.board_now(board);
        crate::attention::entries(
            board,
            &|id| self.run_state(board, id),
            &|card| {
                self.run(card)
                    .map(|run| run.pending.iter().map(Pending::proposal).collect())
                    .unwrap_or_default()
            },
            &|card| self.card(card).and_then(|state| state.asked.clone()),
            &|card| {
                self.faults
                    .iter()
                    .find(|fault| fault.card == Some(card) && fault.part == Part::Run)
                    .map(|fault| fault.text.clone())
            },
            now,
            &|id| self.folder_for(board, id).map(|folder| folder.patience),
        )
    }

    /// What wants the person now, for the rail every screen carries.
    /// Nothing here is stored; the rows come from the graph and from what each
    /// run has asked. A change from the last set is shown to the wrapper
    /// (`NOTIFY-transition`).
    fn attention(&mut self, board: &cards::Board) -> AttentionView {
        let entries = self.attention_entries(board);
        let asks = |card: u64| {
            self.run(card)
                .map(|run| run.pending.iter().map(Pending::proposal).collect())
                .unwrap_or_default()
        };
        let view = cards::attention_of(
            board,
            entries.clone(),
            &|id| self.run_state(board, id),
            &asks,
        );
        self.notice_transition(&entries);
        view
    }

    /// Tells the wrapper what entered and left the set since the last wake.
    fn notice_transition(&mut self, entries: &[crate::attention::Entry]) {
        let after = Self::keys(entries);
        let Some(before) = self.attention_seen.replace(after.clone()) else {
            self.attention_notified.extend(after);
            return;
        };
        let mut new_cards: BTreeSet<u64> = BTreeSet::new();
        for entry in entries {
            let key = NoticeKey {
                card: entry.card.number(),
                rule: entry.rule.to_owned(),
                version: entry.version,
            };
            if !before.contains(&key) && !self.attention_notified.contains(&key) {
                new_cards.insert(key.card);
            }
        }
        let mut shown: BTreeSet<u64> = BTreeSet::new();
        for entry in entries {
            let card = entry.card.number();
            if !new_cards.contains(&card) || !shown.insert(card) {
                continue;
            }
            let notice = Notice::raised(card, entry.rule, entry.version.at);
            self.notify.show(&notice);
            self.attention_notified.insert(NoticeKey {
                card,
                rule: entry.rule.to_owned(),
                version: entry.version,
            });
            if shown.len() >= NOTICES_MOST {
                break;
            }
        }
        let before_cards: BTreeSet<u64> = before.iter().map(|key| key.card).collect();
        let after_cards: BTreeSet<u64> = after.iter().map(|key| key.card).collect();
        for card in before_cards.difference(&after_cards) {
            self.notify
                .show_free(&thread_flow_ports::Free { card: *card });
        }
        self.attention_notified.extend(after);
    }

    /// The time a board is read at. A board with no wait needs no clock, so
    /// the scenarios that read one keep the calls they had.
    fn board_now(&self, board: &cards::Board) -> SystemTime {
        if board.assignments.has_wait() {
            self.clock.now()
        } else {
            SystemTime::UNIX_EPOCH
        }
    }

    /// Whether the card's last run failed: its session ends in a fault or
    /// in a model request that failed. A session that cannot be read is a
    /// failure too.
    fn last_run_failed(&self, card: u64) -> bool {
        sessions::entries(self.files.as_ref(), &self.settings.data, card)
            .map_or(true, |entries| sessions::last_failure(&entries).is_some())
    }

    fn help(&self) -> View {
        View::Help(HelpView {
            version: self.settings.version.clone(),
            text_bytes: LIMITS.text_bytes as u64,
            characters_most: runs::CHARACTERS_MOST as u64,
            permissions: self.role_permissions(Role::CardMaker).rows(),
            model: self
                .role_model(Role::CardMaker)
                .as_ref()
                .map(|model| format!("{}/{}", model.provider, model.model)),
        })
    }

    /// What a character would do with a card that is its to start.
    fn character_state(&self) -> RunState {
        if !self.has_a_character() {
            RunState::NoModel
        } else if self.host_state == HostState::Down {
            RunState::HostDown
        } else {
            RunState::Idle
        }
    }

    fn run_state(&self, board: &Board, id: TaskId) -> RunState {
        if let Some(run) = self.run(id.number()) {
            return run.state();
        }
        if self
            .card(id.number())
            .is_some_and(|state| state.asked.is_some())
        {
            return RunState::Asks;
        }
        if !self.is_the_characters_to_start(board, id) {
            return RunState::Idle;
        }
        match self.character_state() {
            RunState::Idle => RunState::Queued,
            other => other,
        }
    }

    /// Whether the board alone says a character's card may start: it did not
    /// break into parts, a character does it, it stands where the character's
    /// next move is work, and nothing it waits on is unfinished.
    fn is_a_characters_card(board: &Board, id: TaskId) -> bool {
        board.graph.parts(id).is_empty()
            && board.graph.task(id).is_some_and(|task| {
                matches!(task.doer(), Doer::Character { .. })
                    && matches!(
                        task.commitment().state(),
                        State::Requested | State::Promised
                    )
                    && ready(&board.graph, id)
            })
    }

    fn is_the_characters_to_start(&self, board: &Board, id: TaskId) -> bool {
        // A card whose character asked waits for the person's answer, and the
        // answer starts the run.
        if self
            .card(id.number())
            .is_some_and(|state| state.asked.is_some())
        {
            return false;
        }
        // A card that sent a message waits on its reply, and the reply starts
        // the run (`specs/07-channels.md`, `MAIL-wait`, `ASG-wait`).
        if board.assignments.wait(id).is_some() {
            return false;
        }
        // A card that goes through a weave first has no task for its doer
        // until its record finishes (`WEAVE-first-task`).
        Self::is_a_characters_card(board, id)
            && match self.first_weave(id) {
                Ok(None) => true,
                Ok(Some(_)) => matches!(
                    first::way(self.store.as_ref(), &board.entries, id),
                    Way::Finished(_)
                ),
                Err(_) => false,
            }
    }

    /// Sends every card that is added and ready, and goes through a weave
    /// first, to that weave (`WEAVE-first-send`). A send that fails is tried
    /// once: the person sends the card again, or a restart does.
    fn send_first(&mut self) -> Vec<View> {
        let Ok(board) = cards::load(self.store.as_ref()) else {
            return Vec::new();
        };
        let mut views = Vec::new();
        for id in by_priority(&board.graph) {
            let card = id.number();
            let added = board.graph.task(id).is_some_and(|task| {
                matches!(
                    task.commitment().state(),
                    State::Requested | State::Promised
                )
            });
            if !added
                || !ready(&board.graph, id)
                || board.assignments.wait(id).is_some()
                || self.run(card).is_some()
                || self.card(card).is_some_and(|state| state.unsent)
            {
                continue;
            }
            let Ok(Some(weave)) = self.first_weave(id) else {
                continue;
            };
            if first::way(self.store.as_ref(), &board.entries, id) != Way::Unsent {
                continue;
            }
            match self.send_to_weave(card, &weave, self.clock.now()) {
                Ok(()) => views.push(View::Changed),
                Err(broken) => {
                    // A post that failed is a fault already; a weave the
                    // person removed is one here.
                    if self.weave_choices().iter().all(|one| one.id != weave) {
                        self.fault(Part::Run, Some(card), &broken.text);
                    }
                    self.card_mut(card).unsent = true;
                    views.push(View::Failed(broken));
                }
            }
        }
        views
    }

    /// The first weave of a card and where the card stands, for its view
    /// (`WEAVE-first-view`).
    fn first_view(
        &self,
        board: &Board,
        id: TaskId,
    ) -> Result<Option<thread_flow_protocol::FirstView>, Failed> {
        use thread_flow_protocol::FirstStands;
        let Some(weave) = self.first_weave(id)? else {
            return Ok(None);
        };
        let there = crate::weaves::waited(&board.assignments, id).is_some()
            || crate::weaves::returned(&board.entries, &board.assignments, id).is_some();
        let stands = match first::way(self.store.as_ref(), &board.entries, id) {
            _ if there => FirstStands::There,
            Way::Finished(_) => FirstStands::Through,
            Way::Unsent if !self.card(id.number()).is_some_and(|state| state.unsent) => {
                FirstStands::Ahead
            }
            Way::Unsent | Way::Sent => FirstStands::Stopped,
        };
        let name = self
            .weave_choices()
            .into_iter()
            .find(|one| one.id == weave)
            .map_or_else(|| weave.clone(), |one| one.name);
        Ok(Some(thread_flow_protocol::FirstView {
            weave,
            name,
            stands,
        }))
    }

    /// The task of a card whose record finished in its first weave, read
    /// whole from the running weave, which alone keeps it
    /// (`WEAVE-first-task`). Empty for a card that goes through none.
    fn first_task(&self, board: &Board, id: TaskId) -> Result<String, Failed> {
        if self.first_weave(id)?.is_none() {
            return Ok(String::new());
        }
        let Way::Finished(sent) = first::way(self.store.as_ref(), &board.entries, id) else {
            return Err(failed(
                ErrorKind::Refused,
                &format!("card {} has not come through its weave", id.number()),
            ));
        };
        let at = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .weave(&sent.weave)
            .map(|body| (crate::weaves::running(body), body.name.clone()));
        let Some((at, name)) = at else {
            return Err(failed(
                ErrorKind::Refused,
                &format!("no weave has the id {}", sent.weave),
            ));
        };
        self.weave
            .record(&at, &sent.record)
            .map(|record| first::task(&name, &record.fields))
            .map_err(|err| {
                failed(
                    ErrorKind::Refused,
                    &format!(
                        "card {} does not start yet: its task could not be read from the weave {name}: {err}",
                        id.number()
                    ),
                )
            })
    }

    /// The outer loop's one step: starts the characters' ready cards, in the
    /// order of `TASK-order`, while characters are free. A card that waits on
    /// another starts only once that one is accepted (`TASK-ready`).
    fn schedule(&mut self) -> Vec<View> {
        if self.host_state == HostState::Down || !self.has_room() || !self.has_a_character() {
            return Vec::new();
        }
        let mut board = match cards::load(self.store.as_ref()) {
            Ok(board) => board,
            Err(broken) => {
                self.fault(Part::Store, None, &broken.text);
                return vec![View::Failed(broken)];
            }
        };
        // Dispatch fills a card nobody owns before the scheduler reads the
        // board (ADR 0012, `DSP-invariants`).
        let mut views = match self.dispatch_over(&mut board) {
            Ok(true) => vec![View::Changed],
            Ok(false) => Vec::new(),
            Err(broken) => {
                self.fault(Part::Run, None, &broken.text);
                vec![View::Failed(broken)]
            }
        };
        // A card whose question no answer follows waits for the person, and
        // the scheduler must not start it again after a restart.
        self.resume_asks(&board);
        for id in by_priority(&board.graph) {
            if !self.has_room() || self.host_state == HostState::Down {
                break;
            }
            if self.run(id.number()).is_some()
                || self
                    .card(id.number())
                    .is_some_and(|state| state.drafting.is_some())
                || self.card(id.number()).is_some_and(|state| state.held)
                || !self.is_the_characters_to_start(&board, id)
            {
                continue;
            }
            match self.start(&mut board, id) {
                Ok(()) => views.push(View::Changed),
                Err(broken) => {
                    // The card is tried again at each event, and its reason
                    // is told once while it stays the same.
                    let told = self
                        .faults
                        .iter()
                        .rev()
                        .find(|fault| fault.card == Some(id.number()))
                        .is_some_and(|fault| fault.text == broken.text);
                    if !told {
                        self.fault(Part::Run, Some(id.number()), &broken.text);
                        views.push(View::Failed(broken));
                    }
                }
            }
        }
        views
    }

    /// The folder a card's work belongs to: the folder its evidence names,
    /// else the registered folder that holds the working folder, else the
    /// only folder there is. A workspace with no folder works in place.
    fn folder_for(&self, board: &Board, id: TaskId) -> Option<crate::resources::Folder> {
        let registry = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let folders = registry.folders();
        if folders.is_empty() {
            return None;
        }
        if let Some(pointer) = board
            .graph
            .task(id)
            .and_then(|task| task.evidence())
            .and_then(|evidence| Pointer::parse(evidence.as_str()))
            && let Some(folder) = folders.iter().find(|folder| folder.id == pointer.folder)
        {
            return Some(folder.clone());
        }
        let root = &self.settings.folder;
        let mut fitting: Vec<&crate::resources::Folder> = folders
            .iter()
            .filter(|folder| {
                folder
                    .location
                    .path()
                    .is_some_and(|at| root.starts_with(at) || at.starts_with(root))
            })
            .collect();
        fitting.sort_by_key(|folder| folder.location.as_path().as_os_str().len());
        if let Some(folder) = fitting.pop() {
            return Some(folder.clone());
        }
        if folders.len() == 1 {
            folders.first().cloned()
        } else {
            None
        }
    }

    /// Opens the card's place for its folder and revision, when its folder
    /// can host one (`RUN-forge-flow`). The revision is the one its evidence
    /// names, else the folder's default branch.
    fn open_place(&mut self, board: &Board, id: TaskId) -> Result<Option<runs::At>, Failed> {
        let card = id.number();
        let Some(folder) = self.folder_for(board, id) else {
            return Ok(None);
        };
        let task = board
            .graph
            .task(id)
            .ok_or_else(|| failed(ErrorKind::NoSuchCard, &card.to_string()))?;
        let rev = task
            .evidence()
            .and_then(|evidence| Pointer::parse(evidence.as_str()))
            .filter(|pointer| pointer.folder.is_empty() || pointer.folder == folder.id)
            .map_or_else(|| folder.branch.clone(), |pointer| pointer.rev);
        let place = self.forge.open(&folder.id, &rev, card).map_err(|err| {
            failed(
                ErrorKind::Refused,
                &format!(
                    "the place of card {card} in the folder {} could not open: {err}",
                    folder.id
                ),
            )
        })?;
        if place.root.path().is_none() {
            return Err(failed(
                ErrorKind::Refused,
                &format!("the place of card {card} is not on this device"),
            ));
        }
        Ok(Some(runs::At {
            gate: cut(
                &folder.gate.join(" "),
                thread_flow_domain::assignment::NAME_BYTES,
            ),
            gate_words: folder.gate,
            folder: folder.id,
            place,
            rev,
        }))
    }

    /// The root a card's file tools work under: its place, or the working
    /// folder when it has none.
    fn work_root(&self, card: u64) -> PathBuf {
        self.run(card)
            .and_then(|run| run.at.as_ref())
            .and_then(runs::At::root)
            .unwrap_or_else(|| self.settings.folder.clone())
    }

    /// The branch and head sha a card's view shows, when its folder has a
    /// place for it.
    fn card_place(&self, board: &Board, number: u64) -> Option<(String, String)> {
        let branch = runs::branch(number);
        if let Some(at) = self.run(number).and_then(|run| run.at.as_ref()) {
            return Some((branch, at.place.head.clone()));
        }
        let folder = self.folder_for(board, TaskId::numbered(number))?;
        let head = self.forge.head(&folder.id, number).ok()?;
        Some((branch, head.sha))
    }

    /// What the card's branch changes in its folder, cut to what a view
    /// holds (`RUN-change-shown`). None when it changes nothing that has not
    /// landed, or git does not say.
    fn card_change(&self, board: &Board, id: TaskId) -> Option<thread_flow_protocol::ChangeView> {
        use thread_flow_protocol::{ChangeView, DIFF_BYTES};
        let folder = self.folder_for(board, id)?;
        let whole = self.forge.diff(&folder.id, id.number()).ok()?;
        (!whole.is_empty()).then(|| ChangeView {
            text: cut(&whole, DIFF_BYTES),
            more: whole.len() > DIFF_BYTES,
        })
    }

    fn start(&mut self, board: &mut Board, id: TaskId) -> Result<(), Failed> {
        self.start_with(board, id, Going::On, None)
    }

    /// Starts a character on a card: the first message is the card's context
    /// and what the doer and the person already said to each other, and it says
    /// to go on when the person has just answered a question.
    fn start_with(
        &mut self,
        board: &mut Board,
        id: TaskId,
        going: Going,
        said: Option<&str>,
    ) -> Result<(), Failed> {
        let card = id.number();
        let entries =
            sessions::entries(self.files.as_ref(), &self.settings.data, card).map_err(|err| {
                failed(
                    ErrorKind::BrokenStore,
                    &format!("the session of card {card}: {err}"),
                )
            })?;
        let Some(task) = board.graph.task(id) else {
            return Ok(());
        };
        // The first message is the card's, built from the session the run goes
        // on from: what the doer and the person said to each other there, so a
        // later run has the earlier exchanges too (A4).
        let exchanges: Vec<(String, String)> = sessions::exchanges(&entries)
            .0
            .into_iter()
            .map(|(question, answer)| (question.to_owned(), answer.to_owned()))
            .collect();
        let mut prompt = context::prompt(&board.graph, id, &exchanges);
        prompt.push_str(&self.first_task(board, id)?);
        if going == Going::FromAnAnswer {
            prompt.push_str(context::GO_ON);
        }
        if let Some(said) = said {
            prompt.push_str("\n\n");
            prompt.push_str(said);
        }
        let Doer::Character { model: name } = task.doer().clone() else {
            return Ok(());
        };
        let character = self.character_named(&name);
        let named = character
            .as_ref()
            .filter(|one| one.enabled)
            .map(|one| one.name.clone());
        let empty_cast = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .characters()
            .is_empty();
        let from_a_thread = self
            .card(id.number())
            .is_some_and(|state| state.notes.thread.is_some());
        let (model, system, (tools, off), permissions) = match character {
            Some(one) if one.enabled => (
                Model {
                    provider: one.provider,
                    model: one.model,
                },
                context::system_with(&one.prompt),
                doer_tools(one.tools, from_a_thread, self.settings.scripts),
                one.permissions,
            ),
            Some(one) => {
                return Err(failed(
                    ErrorKind::NoCharacter,
                    &format!("the character {} is disabled", one.name),
                ));
            }
            None if empty_cast => {
                let Some(model) = self.settings.model.clone() else {
                    return Err(failed(
                        ErrorKind::NoCharacter,
                        &format!("the character {name} is not in the cast"),
                    ));
                };
                (
                    model,
                    context::system(),
                    doer_tools(
                        self.settings.tools.clone(),
                        from_a_thread,
                        self.settings.scripts,
                    ),
                    self.settings.permissions.clone(),
                )
            }
            None => {
                return Err(failed(
                    ErrorKind::NoCharacter,
                    &format!("the character {name} is not in the cast"),
                ));
            }
        };
        // A run that may change a file works in its card's place, when its
        // folder can host one (`RUN-forge-flow`). A read-only run keeps the
        // working folder as it is.
        let changes_files = tools
            .iter()
            .any(|tool| matches!(tool, Tool::Edit | Tool::Write | Tool::Run))
            || permissions.get(ActionKind::ChangeFile) != Permission::Never;
        let at = if changes_files {
            self.open_place(board, id)?
        } else {
            None
        };
        if let Err(err) = self.source.open(card) {
            return Err(failed(
                ErrorKind::BrokenStore,
                &format!("the scratch area of card {card}: {err}"),
            ));
        }
        if let Some(root) = at.as_ref().and_then(runs::At::root)
            && let Err(err) = self.source.start_in(card, &root)
        {
            return Err(failed(
                ErrorKind::BrokenStore,
                &format!("the place of card {card}: {err}"),
            ));
        }
        let cwd = at
            .as_ref()
            .and_then(runs::At::root)
            .unwrap_or_else(|| self.settings.folder.clone());
        let proposing = tools.contains(&Tool::Propose);
        let handed = !tools.is_empty();
        let look_up = tools.contains(&Tool::LookUp);
        let run = ToHost::Run {
            run: runs::run_id(card),
            cwd: cwd.display().to_string(),
            system,
            prompt: prompt.to_owned(),
            model,
            tools,
            entries,
        };
        // One reading of the clock for the run: the date it is told and the
        // time it starts.
        let now = self.clock.now();
        let about = context::Told {
            name: named,
            off,
            tools: handed,
            look_up,
            ..context::Told::of(Role::Doer)
        };
        if !self.tell_run(card, &run, now, about) {
            return Ok(());
        }
        // The slot was checked by the caller, so this records the run.
        if self.start_run(card, now, permissions) {
            if let Some(at) = at
                && let Some(run) = self.run_mut(card)
            {
                run.at = Some(at);
            }
            if proposing {
                let pin = self.audit_pin(card);
                if let Some(run) = self.run_mut(card) {
                    run.pin = Some(pin);
                }
            }
            self.alarms.push(Alarm::Arm {
                card,
                after: runs::RUN_TIME_MOST,
            });
        } else {
            self.fault(
                Part::Run,
                Some(card),
                "the run started with no room left to record it",
            );
        }
        if task.commitment().state() == State::Requested {
            let promise = Change::Make {
                task: id,
                by: Party::Performer,
                mv: Move::Promise,
            };
            cards::write(
                self.store.as_mut(),
                &mut board.graph,
                Writer::Character(name),
                self.clock.now(),
                promise,
            )?;
        }
        Ok(())
    }

    fn host_record(&mut self, record: FromHost) -> Vec<View> {
        // The whole answer has come, or the run is over: the words so far
        // are in the session now, or nowhere (`RUN-partial`).
        if let FromHost::Entry { run, .. }
        | FromHost::Used { run, .. }
        | FromHost::Settled { run, .. } = &record
            && let Some(card) = runs::parse_run(run).map(runs::RunName::card)
            && let Some(state) = self.cards.get_mut(&card)
        {
            state.partial = None;
        }
        match record {
            FromHost::Ready { .. } => {
                self.end_every_run();
                self.host_state = HostState::Up;
                vec![View::Changed]
            }
            FromHost::Ask { id, run, question } => {
                if let Some(card) = runs::draft_of(&run) {
                    let outcome = self.answer_draft(card, question);
                    self.reply(id, outcome);
                    return vec![View::Changed];
                }
                if let Some(card) = runs::explain_of(&run) {
                    let outcome = if self
                        .card(card)
                        .is_some_and(|state| state.advising.is_some())
                    {
                        refused(HostError::NoSuchRun, &run)
                    } else {
                        self.answer_explain(card, question)
                    };
                    self.reply(id, outcome);
                    return Vec::new();
                }
                let card = runs::card_of(&run).filter(|&card| self.run(card).is_some());
                let outcome = match card {
                    Some(card) => self.answer(card, id, question),
                    None => Some(refused(HostError::NoSuchRun, &run)),
                };
                match outcome {
                    Some(outcome) => {
                        self.reply(id, outcome);
                        Vec::new()
                    }
                    None => vec![View::Changed],
                }
            }
            FromHost::Entry { run, entry } if runs::draft_of(&run).is_some() => {
                let Some(card) = runs::draft_of(&run) else {
                    return Vec::new();
                };
                let Some(said) = self
                    .card(card)
                    .and_then(|state| state.drafting.as_ref())
                    .map(|drafting| drafting.said.clone())
                else {
                    return Vec::new();
                };
                // The person's own words are marked as theirs, by the core.
                let entry = sessions::marked_as_said(&entry, &said).unwrap_or(entry);
                self.keep_entry(card, &entry)
            }
            FromHost::Settled { run, ending, .. } if runs::draft_of(&run).is_some() => {
                let Some(card) = runs::draft_of(&run) else {
                    return Vec::new();
                };
                let Some(drafting) = self.card_mut(card).drafting.take() else {
                    return Vec::new();
                };
                // A card maker that used its last request ends there; the
                // person is told when it left neither a question nor a draft
                // (`CORE-maker-last`).
                if drafting.bound || (drafting.last && matches!(ending, Ending::Done { .. })) {
                    return if drafting.ended {
                        vec![View::Changed]
                    } else {
                        vec![
                            View::Changed,
                            View::Failed(failed(ErrorKind::DraftUnfinished, DRAFT_UNFINISHED)),
                        ]
                    };
                }
                match ending {
                    Ending::Failed { text } => vec![
                        View::Changed,
                        View::Failed(failed(ErrorKind::DraftFailed, &text)),
                    ],
                    Ending::Done { .. } | Ending::Stopped => vec![View::Changed],
                }
            }
            FromHost::Entry { run, .. } if runs::explain_of(&run).is_some() => {
                // The explanation is kept as the core writes it, when the run
                // settles; the host's own entries are not the card's session.
                Vec::new()
            }
            FromHost::Entry { run, entry } => {
                let Some(card) = runs::card_of(&run).filter(|&card| self.run(card).is_some())
                else {
                    self.stray("an entry", &run);
                    return Vec::new();
                };
                self.keep_entry(card, &entry)
            }
            FromHost::Settled { run, ending, .. } if runs::explain_of(&run).is_some() => {
                let Some(card) = runs::explain_of(&run) else {
                    return Vec::new();
                };
                if self.card_mut(card).advising.take().is_some() {
                    return self.advised(card, &ending);
                }
                if self.card_mut(card).explaining.take().is_none() {
                    return Vec::new();
                }
                self.explained(card, &ending)
            }
            FromHost::Settled {
                run,
                ending,
                spent_ms,
            } => {
                let Some(card) = runs::card_of(&run) else {
                    self.stray("the end", &run);
                    return Vec::new();
                };
                let Some(finished) = self.card_mut(card).run.take() else {
                    self.stray("the end", &run);
                    return Vec::new();
                };
                self.alarms.push(Alarm::Disarm { card });
                match self.settle(card, &finished, &ending, spent_ms) {
                    Ok(()) => vec![View::Changed],
                    Err(broken) => {
                        // The run's end could not be written. Starting the
                        // card again would spend model time each round the
                        // store stays broken, so it waits for a restart.
                        self.card_mut(card).held = true;
                        self.fault(
                            Part::Store,
                            Some(card),
                            &format!("the run's end could not be written: {}", broken.text),
                        );
                        vec![View::Changed, View::Failed(broken)]
                    }
                }
            }
            FromHost::Partial { run, text } => self.partial(&run, text),
            FromHost::Used { run, used } => self.record_use(&run, used),
            FromHost::Fault { run, text } => {
                let card = run
                    .as_deref()
                    .and_then(runs::card_of)
                    .filter(|&card| self.run(card).is_some());
                self.fault(Part::Host, card, &text);
                vec![View::Changed]
            }
        }
    }

    /// A record for a run that is not running: the host and the core
    /// disagree about what runs, and that is a fault.
    fn stray(&mut self, what: &str, run: &str) {
        let run = cut(run, NAME_BYTES);
        self.fault(
            Part::Host,
            None,
            &format!("the model host sent {what} of the run {run:?}, which is not running"),
        );
    }

    /// Keeps the words a running run's request has written so far, in
    /// memory alone, cut to what a view carries (`RUN-partial`). Words of a
    /// run that is not running are dropped: the run ended meanwhile.
    fn partial(&mut self, run: &str, text: String) -> Vec<View> {
        let running = match runs::parse_run(run) {
            Some(runs::RunName::Card(card)) => self.run(card).is_some().then_some(card),
            Some(runs::RunName::Draft(card)) => self
                .card(card)
                .is_some_and(|state| state.drafting.is_some())
                .then_some(card),
            Some(runs::RunName::Explain(card)) => self
                .card(card)
                .is_some_and(|state| state.explaining.is_some() || state.advising.is_some())
                .then_some(card),
            None => None,
        };
        let Some(card) = running else {
            return Vec::new();
        };
        if let Some(state) = self.cards.get_mut(&card) {
            state.partial = Some(cut(&text, PARTIAL_BYTES));
        }
        vec![View::Changed]
    }

    fn reply(&mut self, id: u64, outcome: Outcome) {
        self.tell_host(None, &ToHost::Reply { id, outcome });
    }

    /// Answers a question from an explanation's run: its context, within a
    /// few requests, and nothing else, since it has no tools.
    fn answer_explain(&mut self, card: u64, question: Question) -> Outcome {
        if self.card_mut(card).explaining.is_none() {
            return refused(HostError::NoSuchRun, &runs::explain_id(card));
        }
        match question {
            Question::Context { messages, room } => {
                let count = self
                    .card_mut(card)
                    .explaining
                    .unwrap_or(0)
                    .saturating_add(1);
                self.card_mut(card).explaining = Some(count);
                if count > EXPLAIN_REQUESTS_MOST {
                    let _ = self.tell_host(
                        Some(card),
                        &ToHost::Stop {
                            run: runs::explain_id(card),
                        },
                    );
                    return refused(
                        HostError::Never,
                        "the explanation reached its bound and was stopped",
                    );
                }
                fitted(messages, room)
            }
            _ => refused(HostError::Never, "an explanation has no tools"),
        }
    }

    /// Answers one question from the card maker's run: its context within a
    /// bound, and its three tools, each on a card still in draft. The tools
    /// write the person's own entries on the person's own draft, so they
    /// happen alone, unless the permissions never allow writing entries.
    fn answer_draft(&mut self, card: u64, question: Question) -> Outcome {
        let permissions = self.role_permissions(Role::CardMaker);
        if self
            .card(card)
            .and_then(|state| state.drafting.as_ref())
            .is_none()
        {
            return refused(HostError::NoSuchRun, &runs::draft_id(card));
        }
        match question {
            Question::Context { messages, room } => {
                let requests = self
                    .card(card)
                    .and_then(|state| state.drafting.as_ref())
                    .map_or(0, |drafting| drafting.requests)
                    .saturating_add(1);
                if let Some(drafting) = self.card_mut(card).drafting.as_mut() {
                    drafting.requests = requests;
                }
                if requests > DRAFT_REQUESTS_MOST {
                    if let Some(drafting) = self.card_mut(card).drafting.as_mut() {
                        drafting.bound = true;
                    }
                    let _ = self.tell_host(
                        Some(card),
                        &ToHost::Stop {
                            run: runs::draft_id(card),
                        },
                    );
                    return refused(
                        HostError::Never,
                        "the card maker reached its bound and was stopped",
                    );
                }
                let last = requests == DRAFT_REQUESTS_MOST;
                if let Some(drafting) = self.card_mut(card).drafting.as_mut() {
                    drafting.last |= last;
                }
                match fitted(messages, room) {
                    // Its last request ends its work: a question or a draft
                    // (`CORE-maker-last`).
                    Outcome::Context { messages, .. } if last => Outcome::Context {
                        messages,
                        tools: Some(DRAFT_LAST_TOOLS.to_vec()),
                    },
                    other => other,
                }
            }
            q @ (Question::Access { .. }
            | Question::ReadFile { .. }
            | Question::ListDir { .. }
            | Question::Glob { .. }
            | Question::Search { .. }) => self
                .look(card, q)
                .unwrap_or_else(|| refused(HostError::Never, "the card maker has no such tool")),
            Question::Permit { tool, args } => {
                if matches!(tool.as_str(), "read" | "ls" | "find" | "grep") {
                    let mut checked = permissions::check(
                        &permissions,
                        self.files.as_ref(),
                        &self.settings.folder,
                        &tool,
                        &args,
                    );
                    let allowed = checked.permission == Permission::Alone;
                    if checked.permission == Permission::Propose {
                        checked.reason = String::from(
                            "the person's permissions ask before a look, and the card maker cannot ask for one while it drafts",
                        );
                    }
                    let decided = if allowed {
                        Decided::Alone
                    } else {
                        Decided::Never
                    };
                    if let Err(reason) = self.record(card, &tool, &checked, decided) {
                        return Outcome::Refused { reason };
                    }
                    if allowed {
                        if let Some(drafting) = self.card_mut(card).drafting.as_mut() {
                            drafting.read = true;
                        }
                        return Outcome::Allowed;
                    }
                    return Outcome::Refused {
                        reason: checked.reason,
                    };
                }
                let known = matches!(tool.as_str(), "draft" | "ask" | "ready");
                let allowed = known && permissions.get(ActionKind::WriteEntry) != Permission::Never;
                let checked = permissions::Checked {
                    permission: if allowed {
                        Permission::Alone
                    } else {
                        Permission::Never
                    },
                    action: known.then_some(ActionKind::WriteEntry),
                    summary: cut(&tool, LIMITS.text_bytes),
                    reason: String::from("the card maker has no such tool, or may not write"),
                };
                let decided = if allowed {
                    Decided::Alone
                } else {
                    Decided::Never
                };
                if let Err(reason) = self.record(card, &tool, &checked, decided) {
                    return Outcome::Refused { reason };
                }
                if allowed {
                    Outcome::Allowed
                } else {
                    Outcome::Refused {
                        reason: checked.reason,
                    }
                }
            }
            Question::Draft {
                title,
                brief,
                needs,
                uses,
                weave,
            } => {
                let drafted = self.draft_tool(
                    card,
                    &Fields {
                        title,
                        brief,
                        needs,
                        uses,
                        weave,
                    },
                );
                self.ended_work(card, &drafted);
                drafted
            }
            Question::AskPerson { question } => {
                let asked = self.ask_tool(card, &question);
                self.ended_work(card, &asked);
                asked
            }
            Question::Parts { parts } => self.parts_tool(card, parts),
            Question::Ready => {
                let ready = self.ready_tool(card);
                self.ended_work(card, &ready);
                ready
            }
            _ => refused(HostError::Never, "the card maker has no such tool"),
        }
    }

    /// Notes that the card maker's run ended its work with a question or a
    /// draft, when `outcome` says its tool did what it asked.
    fn ended_work(&mut self, card: u64, outcome: &Outcome) {
        let done = !matches!(outcome, Outcome::Refused { .. } | Outcome::Failed { .. });
        if let Some(drafting) = self.card_mut(card).drafting.as_mut() {
            drafting.ended |= done;
        }
    }

    /// The folder an auditor's run reads: the registered folder whose place
    /// holds the working folder, else the first folder or base the person
    /// registered, else the working folder itself. One folder or base per run
    /// (`AUD-bound`).
    fn audit_folder(&self) -> String {
        let registry = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut folders = registry.folders().iter().filter_map(|one| {
            one.location.path().map(|path| {
                let fits = self.settings.folder.starts_with(path)
                    || path.starts_with(&self.settings.folder);
                (fits, path.as_os_str().len(), one.id.clone())
            })
        });
        if let Some((_, _, id)) = folders
            .clone()
            .filter(|(fits, _, _)| *fits)
            .max_by_key(|(_, len, _)| *len)
        {
            return id;
        }
        if let Some((_, _, id)) = folders.next() {
            return id;
        }
        if let Some(base) = registry.knowledge().first() {
            return base.id.clone();
        }
        self.settings
            .folder
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("folder")
            .to_owned()
    }

    /// Pins the folder and revision an auditor's run reads, once, at its
    /// start. The model never chooses the revision (`AUD-rev`).
    fn audit_pin(&self, card: u64) -> auditor::Pin {
        let folder = self.audit_folder();
        let rev = auditor::rev_of(
            self.files.as_ref(),
            self.source.as_ref(),
            card,
            &self.settings.folder,
        );
        auditor::Pin::at(card, &folder, &rev)
    }

    /// The `propose` tool: the auditor writes the person's drafts, with itself
    /// as their author, after every pointer resolves and none is already on a
    /// live card (`AUD-propose`, `AUD-evidence`, `AUD-dedupe`).
    fn propose_tool(&mut self, card: u64, cards: Vec<thread_flow_ports::ProposalDraft>) -> Outcome {
        let Some(pin) = self.run(card).and_then(|run| run.pin.clone()) else {
            return refused(
                HostError::Never,
                "this run did not pin a folder, so it cannot propose",
            );
        };
        let already = self.run(card).map_or(0, |run| run.proposed);
        if already.saturating_add(cards.len()) > auditor::DRAFTS_MOST {
            return Outcome::Refused {
                reason: format!(
                    "a run proposes at most {} cards, and this would make {}",
                    auditor::DRAFTS_MOST,
                    already.saturating_add(cards.len())
                ),
            };
        }
        let board = match cards::load(self.store.as_ref()) {
            Ok(board) => board,
            Err(broken) => return refused(HostError::Never, &broken.text),
        };
        let author = match board
            .graph
            .task(TaskId::numbered(card))
            .map(|task| task.doer().clone())
        {
            Some(Doer::Character { model: name }) => {
                let model = self
                    .character_named(&name)
                    .map_or_else(|| name.clone(), |one| one.model);
                thread_flow_domain::task::DoerId::Character { name, model }
            }
            Some(Doer::Person) | None => thread_flow_domain::task::DoerId::Person,
            Some(Doer::Nobody) => thread_flow_domain::task::DoerId::Person,
        };
        let now = self.clock.now();
        match auditor::propose(
            self.store.as_mut(),
            self.files.as_ref(),
            self.source.as_ref(),
            &self.settings.folder,
            now,
            &author,
            &pin,
            &cards,
        ) {
            Ok(made) => {
                if let Some(run) = self.run_mut(card) {
                    run.proposed = run.proposed.saturating_add(made.len());
                }
                Outcome::Done
            }
            Err(reason) => Outcome::Refused { reason },
        }
    }

    /// The weave the card goes through before its doer starts, or none.
    fn first_weave(&self, id: TaskId) -> Result<Option<String>, Failed> {
        first::first(self.store.as_ref(), id).map_err(|err| {
            failed(
                ErrorKind::BrokenStore,
                &format!("the weave card {} goes through first: {err}", id.number()),
            )
        })
    }

    /// The weave a `draft` call sets, checked against the list its run was
    /// given (`WEAVE-first-set`). The outer none is a call that says nothing
    /// of a weave.
    fn weave_set(&self, card: u64, fields: &Fields) -> Result<Option<Option<String>>, String> {
        let Some(said) = &fields.weave else {
            return Ok(None);
        };
        let listed = self
            .card(card)
            .and_then(|state| state.drafting.as_ref())
            .map(|drafting| drafting.weaves.clone())
            .unwrap_or_default();
        let chosen = first::chosen(said, &listed)?;
        let parts = self
            .card(card)
            .is_some_and(|state| !state.notes.parts.is_empty());
        if chosen.is_some() && parts {
            return Err(String::from(
                "the weave: a card that breaks into parts goes through none; call parts with an empty list first, or set none",
            ));
        }
        Ok(Some(chosen.map(str::to_owned)))
    }

    /// The `draft` tool: the title, brief, needs, uses and the weave, all or
    /// none.
    fn draft_tool(&mut self, card: u64, fields: &Fields) -> Outcome {
        let mut board = match self.draft_card(card) {
            Ok(board) => board,
            Err(broken) => return refused(HostError::Never, &broken.text),
        };
        let id = TaskId::numbered(card);
        let changes = match drafts::changes(&board.graph, id, fields) {
            Ok(changes) => changes,
            Err(why) => return Outcome::Refused { reason: why },
        };
        let weave = match self.weave_set(card, fields) {
            Ok(weave) => weave,
            Err(why) => return Outcome::Refused { reason: why },
        };
        let now = self.clock.now();
        for change in changes {
            if let Err(broken) = cards::write(
                self.store.as_mut(),
                &mut board.graph,
                Writer::Person,
                now,
                change,
            ) {
                return refused(HostError::Device, &broken.text);
            }
        }
        if let Some(weave) = weave
            && let Err(err) = first::keep(self.store.as_mut(), id, weave.as_deref())
        {
            return refused(HostError::Device, &err.to_string());
        }
        Outcome::Done
    }

    /// The `ask` tool for a card's character: one question for the person, and
    /// the run stops there until the answer comes.
    fn ask_doer(&mut self, card: u64, question: &str) -> Outcome {
        let question = question.trim();
        if let Err(why) = permissions::showable(question, LIMITS.text_bytes, Lines::Many) {
            return Outcome::Refused { reason: why };
        }
        if self.card(card).is_some_and(|state| state.asked.is_some()) {
            return Outcome::Refused {
                reason: String::from("the person holds a question from this card already"),
            };
        }
        // The question belongs to the session, so a restart still says what
        // the card waits on, and a later run reads it.
        let written = sessions::entries(self.files.as_ref(), &self.settings.data, card)
            .map_err(|err| err.to_string())
            .and_then(|entries| {
                let entry = sessions::question_entry(
                    &entries,
                    question,
                    &sessions::rfc3339(self.clock.now()),
                );
                sessions::append(self.files.as_mut(), &self.settings.data, card, &entry)
                    .map_err(|err| err.to_string())
            });
        if let Err(err) = written {
            self.fault(
                Part::Session,
                Some(card),
                &format!("the question could not be written to the session: {err}"),
            );
        }
        self.card_mut(card).asked = Some(question.to_owned());
        Outcome::Done
    }

    /// The `ready` tool: the card maker says it has enough to go on. The notes
    /// go into the session, so a restart keeps that too.
    fn ready_tool(&mut self, card: u64) -> Outcome {
        if let Err(broken) = self.draft_card(card) {
            return refused(HostError::Never, &broken.text);
        }
        self.card_mut(card).notes.ready = true;
        self.write_notes(card);
        Outcome::Done
    }

    /// Writes the person's answer to a doer's question at the end of the
    /// card's session, closing the ask there.
    fn write_answer(&mut self, card: u64, answer: &str) -> Result<(), Failed> {
        let entries =
            sessions::entries(self.files.as_ref(), &self.settings.data, card).map_err(|err| {
                failed(
                    ErrorKind::BrokenStore,
                    &format!("the session of card {card}: {err}"),
                )
            })?;
        let entry = sessions::answer_entry(&entries, answer, &sessions::rfc3339(self.clock.now()));
        sessions::append(self.files.as_mut(), &self.settings.data, card, &entry).map_err(|err| {
            failed(
                ErrorKind::BrokenStore,
                &format!("the answer could not be written to the session: {err}"),
            )
        })
    }

    /// The `parts` tool: the fan-out the card maker suggests. A part it
    /// cannot use refuses the whole call, so the draft keeps what it had
    fn parts_tool(&mut self, card: u64, parts: Vec<PartDraft>) -> Outcome {
        if let Err(broken) = self.draft_card(card) {
            return refused(HostError::Never, &broken.text);
        }
        match drafts::parts_check(parts) {
            Ok(parts)
                if !parts.is_empty()
                    && self
                        .first_weave(TaskId::numbered(card))
                        .is_ok_and(|first| first.is_some()) =>
            {
                Outcome::Refused {
                    reason: String::from(
                        "the card goes through a weave first, so it has no parts; set the weave to none with draft before you give parts",
                    ),
                }
            }
            Ok(parts) => {
                self.card_mut(card).notes.parts = parts;
                self.write_notes(card);
                Outcome::Done
            }
            Err(why) => Outcome::Refused { reason: why },
        }
    }

    /// The `ask` tool: the card maker's open question.
    fn ask_tool(&mut self, card: u64, question: &str) -> Outcome {
        if let Err(broken) = self.draft_card(card) {
            return refused(HostError::Never, &broken.text);
        }
        let question = question.trim();
        if let Err(why) = permissions::showable(question, LIMITS.text_bytes, Lines::Many) {
            return Outcome::Refused { reason: why };
        }
        let notes = &mut self.card_mut(card).notes;
        notes.asking = Some(question.to_owned());
        notes.ready = false;
        self.write_notes(card);
        Outcome::Done
    }

    /// Writes what one model request of a live run used, on the card the run
    /// serves. A doer's run writes as the doer;
    /// the card maker's and an explanation's write as the person's
    /// character. A use the store cannot keep is a fault, and the run goes on.
    fn record_use(&mut self, run: &str, used: ModelUse) -> Vec<View> {
        let doing = runs::card_of(run).filter(|&card| self.run(card).is_some());
        let side = runs::draft_of(run)
            .filter(|&card| {
                self.card(card)
                    .is_some_and(|state| state.drafting.is_some())
            })
            .or_else(|| {
                runs::explain_of(run).filter(|&card| {
                    self.card(card)
                        .is_some_and(|state| state.explaining.is_some())
                })
            });
        let Some(card) = doing.or(side) else {
            self.stray("a request's use", run);
            return Vec::new();
        };
        let written = cards::load(self.store.as_ref()).and_then(|mut board| {
            let id = TaskId::numbered(card);
            // The doer's run writes as the doer. A card maker's or an
            // explanation's run answers the person's own ask, and the
            // strategizer owns the model it chose, so no character wrote it.
            let writer = match board.graph.task(id).map(|task| task.doer().clone()) {
                Some(Doer::Character { model: name }) if doing.is_some() => Writer::Character(name),
                _ => Writer::Person,
            };
            let change = Change::Use {
                task: id,
                run: run.to_owned(),
                used,
            };
            let now = self.clock.now();
            cards::write(self.store.as_mut(), &mut board.graph, writer, now, change)
        });
        if let Err(broken) = written {
            self.fault(
                Part::Store,
                Some(card),
                &format!("a request's use could not be written: {}", broken.text),
            );
        }
        vec![View::Changed]
    }

    /// Writes what a settled run means for its task: the model time, then a
    /// code run's branch and gate wait, or done with the result, or the task
    /// given back.
    fn settle(
        &mut self,
        card: u64,
        run: &Run,
        ending: &Ending,
        spent_ms: u64,
    ) -> Result<(), Failed> {
        let mut board = cards::load(self.store.as_ref())?;
        let id = TaskId::numbered(card);
        let Some(Doer::Character { model: name }) =
            board.graph.task(id).map(|task| task.doer().clone())
        else {
            self.fault(
                Part::Run,
                Some(card),
                "a run ended on a card that no character does; nothing was written",
            );
            return Ok(());
        };
        if let Ending::Failed { text } = ending {
            self.fault(Part::Run, Some(card), text);
        }
        let now = self.clock.now();
        let writer = Writer::Character(name);
        if spent_ms > 0 {
            let spend = Change::Spend {
                task: id,
                ms: spent_ms,
            };
            cards::write(
                self.store.as_mut(),
                &mut board.graph,
                writer.clone(),
                now,
                spend,
            )?;
        }
        if self.card(card).is_some_and(|state| state.asked.is_some()) {
            // The run stopped on a question, so the card stays where it was
            // until the person answers.
            return Ok(());
        }
        if matches!(ending, Ending::Done { .. }) {
            // A card that sent a message and waits for its answer is not
            // done: the character finished its turn, and the reply comes
            // later. The card stays as it stood, and the view says it waits
            // (`ASG-wait-done`).
            if board.assignments.wait(id).is_some() {
                return Ok(());
            }
        }
        if matches!(ending, Ending::Done { .. })
            && let Some(at) = run.at.clone()
        {
            // A code run ends on its branch, not on a report: the gate is
            // the next thing that speaks (`RUN-forge-flow`).
            return self.finish_code(card, &mut board, writer, now, &at);
        }
        let change = match ending {
            Ending::Done { text } => {
                let text = cut(text.trim(), LIMITS.text_bytes);
                let result = What::new(if text.is_empty() {
                    "(no answer)"
                } else {
                    &text
                })
                .map_err(|err| failed(ErrorKind::BadText, &err.to_string()))?;
                Change::ReportDone { task: id, result }
            }
            Ending::Failed { .. } | Ending::Stopped => Change::Make {
                task: id,
                by: Party::Performer,
                mv: Move::Release,
            },
        };
        let wrote = match cards::write(
            self.store.as_mut(),
            &mut board.graph,
            writer.clone(),
            now,
            change,
        ) {
            // The task moved on while the character worked, as when the person
            // withdrew it: the run's end changes nothing, and says so.
            Err(Failed {
                error: ErrorKind::Refused,
                text,
            }) => {
                self.fault(
                    Part::Run,
                    Some(card),
                    &format!("the run's end was not written, since the card had moved on: {text}"),
                );
                Ok(())
            }
            other => other,
        };
        if wrote.is_ok() {
            let finished = matches!(ending, Ending::Done { .. });
            let unanswered = self.card(card).and_then(|state| {
                state
                    .notes
                    .sent
                    .iter()
                    .find(|sent| sent.replied.is_none())
                    .cloned()
            });
            let running = board
                .assignments
                .assignment(id)
                .map(|assignment| assignment.state())
                == Some(AssignmentState::Running);
            if let (true, true, Some(sent)) = (finished, running, unanswered) {
                // A send no reply answers keeps the card waiting, though this
                // run woke it to go on (`MAIL-wait`).
                let who = cut(
                    &format!("{}/{}", sent.account, sent.thread),
                    thread_flow_domain::assignment::NAME_BYTES,
                )
                .to_owned();
                assignments::wait(
                    self.store.as_mut(),
                    &mut board,
                    writer,
                    now,
                    id,
                    WaitOn::Person { who },
                    None,
                    Some(assignments::REPLY_CHECK),
                )?;
            } else {
                assignments::end(self.store.as_mut(), &mut board, writer, now, id, finished)?;
            }
        }
        let entries = self.attention_entries(&board);
        self.notice_transition(&entries);
        wrote
    }

    /// Ends a code run on its branch: one commit built from the card, one
    /// push to the card's branch, then the card's one wait on the gate
    /// (`RUN-forge-flow`, `RUN-branch`). It never reports the card done.
    fn finish_code(
        &mut self,
        card: u64,
        board: &mut Board,
        writer: Writer,
        now: SystemTime,
        at: &runs::At,
    ) -> Result<(), Failed> {
        let id = TaskId::numbered(card);
        let brief = board
            .graph
            .task(id)
            .map_or_else(String::new, |task| task.brief().to_owned());
        let message = runs::commit_message(card, &brief, &runs::run_id(card));
        let committed = self
            .forge
            .commit(&at.folder, card, &message)
            .map_err(|err| {
                failed(
                    ErrorKind::Refused,
                    &format!("the work of card {card} could not be committed: {err}"),
                )
            })?;
        let sha = match committed.sha() {
            Some(sha) => sha.to_owned(),
            None => {
                self.forge
                    .head(&at.folder, card)
                    .map_err(|err| {
                        failed(
                            ErrorKind::Refused,
                            &format!("the place of card {card} has no head: {err}"),
                        )
                    })?
                    .sha
            }
        };
        let branch = runs::branch(card);
        let permissions = self.run(card).map_or_else(
            || self.settings.permissions.clone(),
            |run| run.permissions.clone(),
        );
        if permissions.get(ActionKind::Publish) == Permission::Never {
            return Err(failed(
                ErrorKind::Refused,
                &format!("the permissions never allow card {card} to publish"),
            ));
        }
        self.forge
            .push(&at.folder, card, &branch, &sha)
            .map_err(|err| {
                failed(
                    ErrorKind::Refused,
                    &format!("the branch {branch} of card {card} was refused: {err}"),
                )
            })?;
        if board.assignments.wait(id).is_none() {
            assignments::ensure_running(self.store.as_mut(), board, writer.clone(), now, id)?;
            let gate = if at.gate.trim().is_empty() {
                String::from("gate")
            } else {
                at.gate.clone()
            };
            assignments::wait(
                self.store.as_mut(),
                board,
                writer,
                now,
                id,
                WaitOn::Work { run: gate },
                None,
                Some(assignments::CHECK_AGAIN),
            )?;
        }
        // The gate speaks next. It runs on the sha the run pushed, through
        // the same runner a card's local script uses (`GATE-run`).
        if let Some(root) = at.root() {
            self.start_gate(card, &at.folder, &sha, &root, &at.gate_words);
        }
        Ok(())
    }

    /// Starts the folder's gate on `sha` in the card's place. A gate that
    /// cannot start is already red, so the person's accept is refused with
    /// the reason (`GATE-run`).
    fn start_gate(
        &mut self,
        card: u64,
        folder: &str,
        sha: &str,
        root: &std::path::Path,
        words: &[String],
    ) {
        if self
            .card(card)
            .and_then(|state| state.gate.as_ref())
            .is_some()
        {
            return;
        }
        let id = runs::gate_question(card);
        match self.runner.start(card, id, root, words) {
            Ok(()) => {
                self.card_mut(card).gate = Some(GateRun {
                    id,
                    folder: folder.to_owned(),
                    sha: sha.to_owned(),
                });
            }
            Err(err) => {
                let log = gate_log(&format!("the gate could not start: {err}"));
                self.write_gate(card, folder, sha, GateOutcome::Red, &log);
                self.fault(
                    Part::Run,
                    Some(card),
                    &format!("the gate of card {card} could not start: {err}"),
                );
            }
        }
    }

    /// Records the end of the gate this core started.
    fn gate_ran(&mut self, card: u64, outcome: Outcome) -> Vec<View> {
        let Some(gate) = self.card_mut(card).gate.take() else {
            return Vec::new();
        };
        let (outcome, output) = match outcome {
            Outcome::Ran { code, output } => (
                if code == Some(0) {
                    GateOutcome::Green
                } else {
                    GateOutcome::Red
                },
                output,
            ),
            Outcome::Failed { text, .. } => (GateOutcome::Red, text),
            other => (
                GateOutcome::Red,
                format!("the gate did not finish: {other:?}"),
            ),
        };
        self.write_gate(card, &gate.folder, &gate.sha, outcome, &gate_log(&output));
        if outcome.is_green()
            && let Err(broken) = self.report_gate(TaskId::numbered(card), &gate.sha)
        {
            self.fault(
                Part::Store,
                Some(card),
                &format!("the gate's result could not be reported: {}", broken.text),
            );
        }
        vec![View::Changed]
    }

    /// Reports a card done after its gate passes, with the branch, the sha,
    /// and the gate in its result. A card that has already moved on is left
    /// as it is.
    fn report_gate(&mut self, id: TaskId, sha: &str) -> Result<(), Failed> {
        let mut board = cards::load(self.store.as_ref())?;
        let Some(task) = board.graph.task(id) else {
            return Ok(());
        };
        if task.commitment().state() != State::Promised {
            return Ok(());
        }
        let text = cut(
            &format!("branch {} at {sha}; gate green", runs::branch(id.number())),
            LIMITS.text_bytes,
        );
        let result =
            What::new(&text).map_err(|err| failed(ErrorKind::BadText, &err.to_string()))?;
        let writer = assignments::writer_for(&board, id);
        let now = self.clock.now();
        cards::write(
            self.store.as_mut(),
            &mut board.graph,
            writer,
            now,
            Change::ReportDone { task: id, result },
        )
    }

    /// Keeps one gate result as an entry, outside the folder (`GATE-run`).
    fn write_gate(&mut self, card: u64, folder: &str, sha: &str, outcome: GateOutcome, log: &str) {
        let written = cards::load(self.store.as_ref()).and_then(|mut board| {
            let now = self.clock.now();
            cards::write(
                self.store.as_mut(),
                &mut board.graph,
                Writer::Person,
                now,
                Change::Gate {
                    card: TaskId::numbered(card),
                    folder: folder.to_owned(),
                    sha: sha.to_owned(),
                    outcome,
                    log_tail: log.to_owned(),
                },
            )?;
            Ok(board)
        });
        match written {
            Ok(board) => {
                let entries = self.attention_entries(&board);
                self.notice_transition(&entries);
            }
            Err(broken) => self.fault(
                Part::Store,
                Some(card),
                &format!("the gate's result could not be written: {}", broken.text),
            ),
        }
    }

    /// Answers one question from a live run. `None` when the answer waits
    /// for the person.
    fn answer(&mut self, card: u64, id: u64, question: Question) -> Option<Outcome> {
        let folder = self.work_root(card);
        match question {
            Question::Permit { tool, args } => {
                let permissions = self.run(card).map_or_else(
                    || self.settings.permissions.clone(),
                    |run| run.permissions.clone(),
                );
                let checked =
                    permissions::check(&permissions, self.files.as_ref(), &folder, &tool, &args);
                let bound = self.bound_of(card, &tool, &args);
                let decided = match checked.permission {
                    Permission::Alone => Decided::Alone,
                    Permission::Never => Decided::Never,
                    Permission::Propose => {
                        let run = self.run_mut(card)?;
                        if run.pending.len() == PROPOSALS_MOST {
                            return Some(Outcome::Refused {
                                reason: String::from("too many questions wait for the person"),
                            });
                        }
                        if run.pending.iter().any(|waiting| waiting.id == id) {
                            // Two questions with one id could not be told
                            // apart when the person answers.
                            return Some(Outcome::Refused {
                                reason: String::from("a question with this id already waits"),
                            });
                        }
                        if tool == permissions::ADD_WEAVE
                            && run.declined.iter().any(|no| same_weave(no, &bound))
                        {
                            return Some(Outcome::Refused {
                                reason: String::from(
                                    "the person said no to adding this weave in this run: do \
                                     not propose it again",
                                ),
                            });
                        }
                        // A kind the check knows, since only those can be proposed.
                        let action = checked.action?;
                        run.pending.push(Pending {
                            id,
                            tool,
                            action,
                            summary: checked.summary,
                            bound,
                        });
                        return None;
                    }
                };
                if let Err(reason) = self.record(card, &tool, &checked, decided) {
                    return Some(Outcome::Refused { reason });
                }
                if decided == Decided::Alone {
                    self.run_mut(card)?.grant(&tool, Lasting::TheRun);
                    Some(Outcome::Allowed)
                } else {
                    Some(Outcome::Refused {
                        reason: checked.reason,
                    })
                }
            }
            Question::Context { .. } if self.is_over_its_bound(card) => {
                // Every model request asks for its context first, so this is
                // where a run that loops, or lasts too long, ends. The host
                // answers the stop with a settled record.
                self.tell_host(
                    Some(card),
                    &ToHost::Stop {
                        run: runs::run_id(card),
                    },
                );
                Some(refused(
                    HostError::Never,
                    "the run reached its bound and was stopped",
                ))
            }
            Question::Context { messages, room } => Some(fitted(messages, room)),
            Question::WriteFile { path, content } => {
                if content.len() > FILE_BYTES {
                    return Some(refused(
                        HostError::TooLarge,
                        "the file is too large to write",
                    ));
                }
                Some(self.on_a_file(card, Step::Write, &path, |files, real| {
                    files
                        .write(real, content.as_bytes())
                        .map(|()| Outcome::Done)
                }))
            }
            q @ (Question::Access { .. }
            | Question::ReadFile { .. }
            | Question::ListDir { .. }
            | Question::Glob { .. }
            | Question::Search { .. }) => self.look(card, q),
            Question::AskPerson { question } => Some(self.ask_doer(card, &question)),
            Question::Propose { cards } => Some(self.propose_tool(card, cards)),
            Question::AddWeave {
                name,
                file,
                port,
                needs,
            } => Some(self.add_weave_tool(card, &name, &file, port, &needs)),
            Question::Weaves => Some(self.weaves_tool(card)),
            Question::LookUp { query } => Some(self.look_up_tool(card, &query)),
            Question::Draft { .. } | Question::Parts { .. } | Question::Ready => {
                Some(refused(HostError::Never, "this run has no such tool"))
            }
            Question::RunScript { name } => self.run_script(card, id, &name),
            Question::Email { to, subject, body } => Some(self.email(card, &to, &subject, &body)),
        }
    }

    /// The `weaves` tool: the weaves of the registry, in the state the person
    /// reads in the Settings view (`WEAVE-list-tool`).
    fn weaves_tool(&mut self, card: u64) -> Outcome {
        if let Err(outcome) = self.checked(card, Step::Read, ".") {
            return outcome;
        }
        let rows = crate::settings::weave_rows(
            &self
                .settings
                .registry
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        let root = self.work_root(card);
        lines(crate::weave_list::lines(&rows, |file| {
            let real = permissions::inside(self.files.as_ref(), &root, file).ok()?;
            Some(real.strip_prefix(&root).ok()?.display().to_string())
        }))
    }

    /// The `look-up` tool: the passages of Thread Flow's own words the index
    /// finds for `query`, read from the laid-out documents at the hits'
    /// lines, and fitted to what a small model holds (`RUN-look-up`). While
    /// the start's index run holds the index, or before it ever filled it,
    /// the answer says the index is not ready, and the call waits for nothing.
    fn look_up_tool(&mut self, card: u64, query: &str) -> Outcome {
        if let Err(outcome) = self.checked(card, Step::Read, ".") {
            return outcome;
        }
        let said = |text: &str| lines(text.lines().map(str::to_owned).collect());
        let Some(knowledge) = &self.knowledge else {
            return said(look_up::NOT_READY);
        };
        // The index run holds the lock while it fills the index; the core
        // waits for no run (`RUN-look-up`).
        let index = match knowledge.try_lock() {
            Ok(index) => index,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return said(look_up::NOT_READY),
        };
        let hits = index.state(look_up::OWN_WORDS).and_then(|state| {
            if state.folders.is_empty() {
                return Ok(None);
            }
            index
                .search(look_up::OWN_WORDS, query, look_up::PASSAGES_MOST)
                .map(Some)
        });
        drop(index);
        let hits = match hits {
            Ok(Some(hits)) => hits,
            Ok(None) => return said(look_up::NOT_READY),
            Err(_) => {
                return refused(
                    HostError::Device,
                    "the index of Thread Flow's own words did not answer",
                );
            }
        };
        let folders: BTreeMap<String, PathBuf> = {
            let registry = self
                .settings
                .registry
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            hits.iter()
                .filter_map(|hit| {
                    let root = registry.document_set(&hit.folder)?;
                    Some((hit.folder.clone(), root.to_path_buf()))
                })
                .collect()
        };
        let found: Vec<look_up::Found> = hits
            .iter()
            .filter_map(|hit| {
                let file = folders.get(&hit.folder)?.join(&hit.path);
                let text = String::from_utf8(self.files.read(&file).ok()?).ok()?;
                let count = hit.lines.end.checked_sub(hit.lines.start)?.checked_add(1)?;
                let passage: Vec<&str> = text
                    .lines()
                    .skip(hit.lines.start.checked_sub(1)?)
                    .take(count)
                    .collect();
                // A hit whose lines the file no longer holds names nothing
                // (`KB-resolve`).
                (passage.len() == count).then(|| look_up::Found {
                    document: hit.path.clone(),
                    about: look_up::about(&text, hit.lines.start, hit.lines.end),
                    text: passage.join(
                        "
",
                    ),
                })
            })
            .collect();
        said(&look_up::answer(&found))
    }

    /// The `add-weave` tool: adds the weave only when the person said yes to
    /// this very call, whatever the character's permissions say, through the
    /// person's own Settings add (`WEAVE-propose-yes`, `WEAVE-propose-held`,
    /// `WEAVE-propose-apply`).
    fn add_weave_tool(
        &mut self,
        card: u64,
        name: &str,
        file: &str,
        port: Option<u16>,
        needs: &[WeaveNeed],
    ) -> Outcome {
        let root = self.work_root(card);
        let Ok(real) = permissions::inside(self.files.as_ref(), &root, file) else {
            return refused(
                HostError::Outside,
                "the weave's file is outside the working folder",
            );
        };
        let bound = weave_bound(name, &real.display().to_string(), port, needs);
        if !self
            .run_mut(card)
            .is_some_and(|run| run.take_for(Step::AddWeave, &bound))
        {
            return refused(
                HostError::Never,
                "no weave is added without the person's yes",
            );
        }
        // The person said yes: the weave is added through the person's own
        // Settings add, with the id its name makes, the file's real place,
        // and the port asked for or one free now (`WEAVE-propose-apply`).
        let port = match port {
            Some(port) => port,
            None => match (self.free_port)() {
                Ok(port) => port,
                Err(err) => {
                    return refused(
                        HostError::Device,
                        &format!("no free port was found for the weave: {err}"),
                    );
                }
            },
        };
        let runs = WeaveRuns {
            file: real.display().to_string(),
            port,
        };
        let id = id_from_name(name);
        let weave = WeaveInput {
            id: id.clone(),
            name: name.to_owned(),
            address: String::new(),
            token_env: None,
            runs: Some(runs),
            // The call carries its needs as plain text, never a setting:
            // a weave a character proposes starts with none (`WEAVE-propose-apply`).
            settings: Vec::new(),
        };
        match self.settings(SettingsOp::AddWeave { weave }) {
            Ok(_) => {
                let address = self
                    .settings
                    .registry
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .weave(&id)
                    .map(|weave| weave.address.clone())
                    .unwrap_or_default();
                lines(vec![format!(
                    "the weave {id} is added and answers at {address}"
                )])
            }
            Err(failed) => refused(HostError::Device, &failed.text),
        }
    }

    /// The `email` tool: sends a reply in the thread the card came from. The
    /// person's yes to the proposal is the run's grant.
    fn email(&mut self, card: u64, to: &[String], subject: &str, body: &str) -> Outcome {
        if !self
            .run_mut(card)
            .is_some_and(|run| run.take_for(Step::Email, &emailed(to, subject, body)))
        {
            return refused(HostError::Never, "no permission was given for this step");
        }
        let shown = permissions::showable(&to.join(", "), NAME_BYTES, Lines::One)
            .and_then(|()| permissions::showable(subject, LIMITS.text_bytes, Lines::One))
            .and_then(|()| permissions::showable(body, LIMITS.text_bytes, Lines::Many));
        if let Err(why) = shown {
            return refused(HostError::TooLarge, &why);
        }
        let thread = self.card(card).and_then(|state| state.notes.thread.clone());
        let Some(thread) = thread else {
            return refused(
                HostError::Never,
                "this card did not come from an email thread",
            );
        };
        let mailbox = match self.mailbox_of(&thread.account) {
            Ok(mailbox) => mailbox,
            Err(failed) => return refused(HostError::Never, &failed.text),
        };
        let now = self.clock.now();
        let draft = Draft {
            to: to.to_vec(),
            subject: subject.to_owned(),
            body: body.to_owned(),
            message_id: message_id(now, card),
            in_reply_to: Some(thread.last.clone()),
            references: vec![thread.last.clone()],
        };
        match self.mail.send(&mailbox, &draft) {
            Ok(sent) => {
                let at = sessions::rfc3339(now);
                let state = self.card_mut(card);
                state.notes.sent.push(SentRef {
                    message_id: sent,
                    account: thread.account.clone(),
                    thread: thread.id,
                    at,
                    replied: None,
                });
                self.write_notes(card);
                // The send enters the card's one wait, on the people who may
                // answer (`MAIL-wait`, `ASG-wait`).
                let mut board = match cards::load(self.store.as_ref()) {
                    Ok(board) => board,
                    Err(failed) => return refused(HostError::Device, &failed.text),
                };
                let id = TaskId::numbered(card);
                let writer = assignments::writer_for(&board, id);
                let who =
                    cut(&to.join(", "), thread_flow_domain::assignment::NAME_BYTES).to_owned();
                // A second send while the card waits keeps the wait it has; the
                // match of a reply reads every send, not only this one.
                let waited = if board.assignments.wait(id).is_some() {
                    Ok(())
                } else {
                    assignments::ensure_running(
                        self.store.as_mut(),
                        &mut board,
                        writer.clone(),
                        now,
                        id,
                    )
                    .and_then(|()| {
                        assignments::wait(
                            self.store.as_mut(),
                            &mut board,
                            writer,
                            now,
                            id,
                            WaitOn::Person { who },
                            None,
                            Some(assignments::REPLY_CHECK),
                        )
                    })
                };
                match waited {
                    Ok(()) => Outcome::Done,
                    Err(failed) => refused(HostError::Device, &failed.text),
                }
            }
            Err(err) => refused(HostError::Device, &err),
        }
    }

    /// Answers a read-only question about the working folder: the same for a
    /// doer's run and for the card maker's.
    fn look(&mut self, card: u64, question: Question) -> Option<Outcome> {
        match question {
            Question::Access { path } => {
                Some(self.on_a_file(card, Step::Read, &path, |files, real| {
                    files.size(real).map(|_| Outcome::Done)
                }))
            }
            Question::ReadFile { path } => {
                Some(self.on_a_file(card, Step::Read, &path, |files, real| {
                    if files.size(real)? > FILE_BYTES as u64 {
                        return Ok(refused(
                            HostError::TooLarge,
                            "the file is too large to read",
                        ));
                    }
                    let bytes = files.read(real)?;
                    Ok(Outcome::Bytes {
                        base64: base64::engine::general_purpose::STANDARD.encode(bytes),
                    })
                }))
            }
            Question::ListDir { path } => Some(self.in_a_folder(card, &path, |core, rel| {
                let names = core.source.list(card, rel)?;
                Ok(lines(names))
            })),
            Question::Glob { path, pattern } => {
                let matcher = match search::glob(&pattern) {
                    Ok(matcher) => matcher,
                    Err(why) => return Some(Outcome::Refused { reason: why }),
                };
                Some(self.in_a_folder(card, &path, |core, rel| {
                    let found = core
                        .source
                        .files(card, rel)?
                        .into_iter()
                        .filter_map(|file| {
                            let under = file.strip_prefix(rel).ok()?.to_path_buf();
                            matcher
                                .is_match(&under)
                                .then(|| under.display().to_string())
                        })
                        .collect();
                    Ok(lines(found))
                }))
            }
            Question::Search {
                path,
                pattern,
                glob,
                ignore_case,
                literal,
            } => {
                let wanted = match search::pattern(&pattern, literal, ignore_case) {
                    Ok(wanted) => wanted,
                    Err(why) => return Some(Outcome::Refused { reason: why }),
                };
                let only = match glob.as_deref().map(search::glob).transpose() {
                    Ok(only) => only,
                    Err(why) => return Some(Outcome::Refused { reason: why }),
                };
                Some(self.in_a_folder(card, &path, |core, rel| {
                    let place = core.source.read_place(card, rel)?;
                    let files = if core.files.size(&place).is_ok() {
                        vec![rel.to_path_buf()]
                    } else {
                        core.source.files(card, rel)?
                    };
                    let mut found = Vec::new();
                    for file in files.iter().take(SEARCHED_MOST) {
                        let under = file.strip_prefix(rel).unwrap_or(file);
                        if only.as_ref().is_some_and(|only| !only.is_match(under)) {
                            continue;
                        }
                        let place = core.source.read_place(card, file)?;
                        if core.files.size(&place)? > FILE_BYTES as u64 {
                            continue;
                        }
                        let Ok(text) = String::from_utf8(core.files.read(&place)?) else {
                            continue;
                        };
                        found.extend(search::matches(file, &text, &wanted));
                        if found.len() > LINES_MOST {
                            break;
                        }
                    }
                    Ok(lines(found))
                }))
            }
            _ => None,
        }
    }

    /// Counts one model request for a card's run, and says whether the run
    /// is now over a bound.
    fn is_over_its_bound(&mut self, card: u64) -> bool {
        let now = self.clock.now();
        self.run_mut(card)
            .is_some_and(|run| run.count_request(now).is_some())
    }

    /// Starts one of the card's local scripts in its scratch area. `None`
    /// once started: the runner's end answers the question.
    fn run_script(&mut self, card: u64, id: u64, name: &str) -> Option<Outcome> {
        if let Err(outcome) = self.checked(card, Step::Write, ".") {
            return Some(outcome);
        }
        let board = match cards::load(self.store.as_ref()) {
            Ok(board) => board,
            Err(broken) => return Some(refused(HostError::Device, &broken.text)),
        };
        let scripts = board
            .graph
            .task(TaskId::numbered(card))
            .map(|task| task.scripts().clone())
            .unwrap_or_default();
        let names: Vec<&str> = scripts.all().iter().map(Script::name).collect();
        let Some(script) = scripts.named(name) else {
            // A script the card does not hold may be one of its folder's
            // (`FOLD-scripts`); it starts as the card's own would.
            let folders = self.folder_scripts(card);
            if let Some((_, words)) = folders.iter().find(|(known, _)| known == name) {
                return self.start_script(card, id, words);
            }
            let names: Vec<&str> = names
                .into_iter()
                .chain(folders.iter().map(|(known, _)| known.as_str()))
                .collect();
            let reason = if names.is_empty() {
                String::from("the card has no script")
            } else {
                format!("the card's scripts are: {}", names.join(", "))
            };
            return Some(Outcome::Refused { reason });
        };
        // A local script runs the command the card wrote, in the folder the
        // card works in. A build script is the gate, and the gate is not the
        // character's to run (`RUN-forge-flow`, `TASK-scripts`).
        if script.kind() == ScriptKind::Build {
            return Some(Outcome::Refused {
                reason: format!(
                    "the build script {} is the gate, not the character's to run",
                    script.name()
                ),
            });
        }
        self.start_script(card, id, script.words())
    }

    /// The local scripts of the folder the card's run has its place in, by
    /// name (`FOLD-scripts`); none for a card with no place.
    fn folder_scripts(&self, card: u64) -> Vec<(String, Vec<String>)> {
        let Some(at) = self.run(card).and_then(|run| run.at.as_ref()) else {
            return Vec::new();
        };
        let registry = self
            .settings
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        registry.folder(&at.folder).map_or_else(Vec::new, |folder| {
            folder
                .scripts
                .iter()
                .map(|script| (script.name.clone(), script.words.clone()))
                .collect()
        })
    }

    /// Starts a local script's words where the card works. `None` once
    /// started: the runner's end answers the question.
    fn start_script(&mut self, card: u64, id: u64, words: &[String]) -> Option<Outcome> {
        let Some(folder) = self.source.workdir(card) else {
            return Some(Outcome::Refused {
                reason: String::from("the card's source has no checkout to run a script in"),
            });
        };
        let started = self.runner.start(card, id, &folder, words);
        match started {
            Ok(()) => None,
            Err(err) => Some(device(&err)),
        }
    }

    /// A look into a folder or across files: the path must be inside the
    /// working folder, the run must hold a grant to read, and `act` gets the
    /// path relative to the source's root.
    fn in_a_folder(
        &mut self,
        card: u64,
        path: &str,
        act: impl FnOnce(&mut Core, &std::path::Path) -> io::Result<Outcome>,
    ) -> Outcome {
        let path = if path.is_empty() { "." } else { path };
        let real = match self.checked(card, Step::Read, path) {
            Ok(real) => real,
            Err(outcome) => return outcome,
        };
        let root = self.work_root(card);
        let Ok(rel) = real.strip_prefix(&root) else {
            return refused(HostError::Outside, "the path is outside the working folder");
        };
        let rel = rel.to_path_buf();
        act(self, &rel).unwrap_or_else(|err| device(&err))
    }

    /// The checks before any step on the device: the path's real place,
    /// inside the working folder and outside thread-flow's records, and a
    /// grant the run holds for the step.
    fn checked(&mut self, card: u64, step: Step, path: &str) -> Result<PathBuf, Outcome> {
        let root = self.work_root(card);
        let real = match permissions::inside(self.files.as_ref(), &root, path) {
            Ok(real) => real,
            Err(why) => return Err(refused(HostError::Outside, &why)),
        };
        if self.settings.data.starts_with(&root) && real.starts_with(&self.settings.data) {
            return Err(refused(
                HostError::Outside,
                "the path is in thread-flow's own records",
            ));
        }
        let place = real.display().to_string();
        let granted = self
            .run_mut(card)
            .is_some_and(|run| run.take_for(step, &place))
            || (matches!(step, Step::Read)
                && self
                    .card(card)
                    .and_then(|state| state.drafting.as_ref())
                    .is_some_and(|drafting| drafting.read));
        if !granted {
            return Err(refused(
                HostError::Never,
                "no permission was given for this step",
            ));
        }
        // The same rule as at the permit, so a grant for the run covers no
        // path a person could not have been shown.
        if let Err(why) = permissions::showable(path, LIMITS.text_bytes, Lines::One) {
            return Err(refused(HostError::Outside, &why));
        }
        Ok(real)
    }

    /// One step on a file: the path must be inside the working folder, and
    /// the run must hold a grant for the step.
    fn on_a_file(
        &mut self,
        card: u64,
        step: Step,
        path: &str,
        act: impl FnOnce(&mut dyn Files, &std::path::Path) -> io::Result<Outcome>,
    ) -> Outcome {
        let real = match self.checked(card, step, path) {
            Ok(real) => real,
            Err(outcome) => return outcome,
        };
        let root = self.work_root(card);
        let Ok(rel) = real.strip_prefix(&root) else {
            return refused(HostError::Outside, "the path is outside the working folder");
        };
        let place = match step {
            Step::Write => self.source.write_place(card, rel),
            Step::Read | Step::Email | Step::AddWeave => self.source.read_place(card, rel),
        };
        match place {
            Ok(place) => act(self.files.as_mut(), &place).unwrap_or_else(|err| device(&err)),
            Err(err) => device(&err),
        }
    }

    /// What a person's yes to a proposed tool call is bound to: the file's
    /// real place, or the name and the message. Empty when the call names
    /// neither, and then the check has refused it already.
    fn bound_of(&self, card: u64, tool: &str, args: &serde_json::Value) -> String {
        let text = |key: &str| {
            args.get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
        };
        if tool == permissions::ADD_WEAVE {
            let root = self.work_root(card);
            let Ok(real) = permissions::inside(self.files.as_ref(), &root, text("file")) else {
                return String::new();
            };
            let port = args
                .get("port")
                .and_then(serde_json::Value::as_u64)
                .and_then(|port| u16::try_from(port).ok());
            let needs: Vec<WeaveNeed> = args
                .get("needs")
                .cloned()
                .and_then(|needs| serde_json::from_value(needs).ok())
                .unwrap_or_default();
            return weave_bound(text("name"), &real.display().to_string(), port, &needs);
        }
        if tool == "email" {
            let to: Vec<String> = args
                .get("to")
                .and_then(serde_json::Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            return emailed(&to, text("subject"), text("body"));
        }
        let root = self.work_root(card);
        permissions::inside(self.files.as_ref(), &root, text("path"))
            .map(|real| real.display().to_string())
            .unwrap_or_default()
    }

    /// Records one check in the audit file. A check that cannot be recorded
    /// does not pass: the error is the reason to refuse.
    fn record(
        &mut self,
        card: u64,
        tool: &str,
        checked: &permissions::Checked,
        decided: Decided,
    ) -> Result<(), String> {
        let record = Audit {
            at: sessions::rfc3339(self.clock.now()),
            card,
            tool: cut(tool, LIMITS.text_bytes),
            action: checked.action,
            permission: checked.permission,
            decided,
            summary: checked.summary.clone(),
        };
        sessions::audit(self.files.as_mut(), &self.settings.data, &record).map_err(|err| {
            let reason = format!("the check could not be recorded: {err}");
            self.fault(Part::Audit, Some(card), &reason);
            reason
        })
    }

    fn decide(&mut self, card: u64, ask: &str, decision: Decision) -> Result<(), Failed> {
        let gone = || failed(ErrorKind::NoSuchAsk, ask);
        let run = self.run_mut(card).ok_or_else(gone)?;
        let at = run
            .pending
            .iter()
            .position(|p| p.id.to_string() == ask)
            .ok_or_else(gone)?;
        let pending = run.pending.remove(at);
        let checked = permissions::Checked {
            permission: Permission::Propose,
            action: Some(pending.action),
            summary: pending.summary.clone(),
            reason: String::new(),
        };
        let decided = match decision {
            Decision::Allow => Decided::Allowed,
            Decision::Refuse => Decided::Refused,
        };
        let outcome = match self.record(card, &pending.tool, &checked, decided) {
            Err(reason) => Outcome::Refused { reason },
            Ok(()) if decided == Decided::Allowed => {
                if let Some(run) = self.run_mut(card) {
                    run.grant_once(&pending.tool, &pending.bound);
                }
                Outcome::Allowed
            }
            Ok(()) => {
                if pending.tool == permissions::ADD_WEAVE
                    && let Some(run) = self.run_mut(card)
                {
                    run.declined.push(pending.bound.clone());
                }
                Outcome::Refused {
                    reason: String::from("the person refused this"),
                }
            }
        };
        self.reply(pending.id, outcome);
        Ok(())
    }
}
