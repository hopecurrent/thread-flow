// SPDX-License-Identifier: LicenseRef-Proprietary
//! The tape: everything that crosses the core's edge, one turn for each
//! event, as plain JSON. A turn holds the event, every call the core made
//! through a port with its answer, and the views, faults and alarms the core
//! gave back. A tape is a baseline: a test keeps one and fails on a diff. A
//! tape is also a recording: replayed, it hands a fresh core the answers the
//! ports gave, and the core must make the same calls and give the same views.
//!
//! The ports are wrapped where the composition root builds them, by the
//! `Taped…` types here, each over the real port when recording and over
//! nothing when replaying. The store is the one port a replay does not
//! answer from the tape: it starts from a copy of the store the recording
//! started from, so only its writes are on the tape, each entry in the
//! written form the domain gives it (`design/seams/service.md`, invariant 13).

use crate::core::{Alarm, Core, Event, Ports, Settings};
use crate::permissions::Permissions;
use base64::Engine as _;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;
use thread_flow_domain::entry::Entry;
use thread_flow_ports::Store;
use thread_flow_ports::folder::{Committed, Cursor, Folder, Head, Merge, OutsideEvent, Place};
use thread_flow_ports::host::{Model, ToHost, Tool};
use thread_flow_ports::weave::{Fields, Health, Post, Reason, Record, Running};
use thread_flow_ports::{
    Clock, DoerInfo, DoerSource, Files, Landed, ModelHost, Runner, Slots, Source, Weave, WeaveError,
};
use thread_flow_protocol::{Fault, PermissionRow, View};

/// The calls that change something outside the core. A replay checks these,
/// in order; every other call only answers a question, and a replay takes
/// its answer from the tape whatever the order.
pub const CHANGES: [&str; 16] = [
    "files.write",
    "files.append",
    "store.append",
    "store.keep-setting",
    "host.send",
    "runner.start",
    "source.open",
    "source.land",
    "source.discard",
    "forge.open",
    "forge.commit",
    "forge.push",
    "forge.merge",
    "forge.forget",
    "forge.observe",
    "forge.start-in",
];

/// One call through a port: which, with what, and what came back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    /// The port and the method, such as `files.read`.
    pub call: String,
    /// What the core passed.
    pub args: Value,
    /// What the port answered: `{"ok": …}` or `{"err": {"kind", "text"}}`
    /// for a call that can fail, the value itself otherwise.
    pub answer: Value,
}

/// One event the core took, and everything that crossed its edge for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    /// The event.
    pub event: Event,
    /// Every call through a port, in order.
    pub calls: Vec<Call>,
    /// The views the core gave back.
    pub views: Vec<View>,
    /// The faults the core made.
    pub faults: Vec<Fault>,
    /// The alarms the core asked for.
    pub alarms: Vec<Alarm>,
}

impl Turn {
    /// What a replay must give again: the calls that change something, the
    /// views, the faults, and the alarms.
    #[must_use]
    pub fn outcome(&self) -> Value {
        json!({
            "changes": self.calls.iter().filter(|call| CHANGES.contains(&call.call.as_str())).collect::<Vec<_>>(),
            "views": self.views.iter().map(compared).collect::<Vec<View>>(),
            "faults": self.faults,
            "alarms": self.alarms,
        })
    }
}

/// A view as a replay compares it: a card's words so far left out, since
/// they come as often as the provider writes and never alike twice
/// (`RUN-partial`).
fn compared(view: &View) -> View {
    match view {
        View::Card(card) => View::Card(Box::new(thread_flow_protocol::CardView {
            partial: None,
            ..(**card).clone()
        })),
        other => other.clone(),
    }
}

/// The settings a core started with, as a tape keeps them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TapedSettings {
    /// The character's name.
    pub character: String,
    /// The model.
    pub model: Option<Model>,
    /// The tools a run is given.
    pub tools: Vec<Tool>,
    /// Whether a card's local scripts could run. Written only when they
    /// could not, so a tape kept before it was taped reads as it was made.
    #[serde(default = "could", skip_serializing_if = "Clone::clone")]
    pub scripts: bool,
    /// The working folder, in its written form ([`Written`]).
    #[serde(with = "written")]
    pub folder: PathBuf,
    /// The data folder, in its written form ([`Written`]).
    #[serde(with = "written")]
    pub data: PathBuf,
    /// The permissions, row by row.
    pub permissions: Vec<PermissionRow>,
    /// The program's version.
    pub version: String,
}

impl From<&Settings> for TapedSettings {
    fn from(settings: &Settings) -> TapedSettings {
        TapedSettings {
            character: settings.character.clone(),
            model: settings.model.clone(),
            tools: settings.tools.clone(),
            scripts: settings.scripts,
            folder: settings.folder.clone(),
            data: settings.data.clone(),
            permissions: settings.permissions.rows(),
            version: settings.version.clone(),
        }
    }
}

impl From<&TapedSettings> for Settings {
    fn from(taped: &TapedSettings) -> Settings {
        Settings {
            dealer_speaks: false,
            character: taped.character.clone(),
            model: taped.model.clone(),
            tools: taped.tools.clone(),
            scripts: taped.scripts,
            folder: taped.folder.clone(),
            data: taped.data.clone(),
            permissions: taped
                .permissions
                .iter()
                .fold(Permissions::none(), |all, row| {
                    all.with(row.action, row.permission)
                }),
            registry: std::sync::Arc::new(std::sync::Mutex::new(
                crate::resources::Registry::default(),
            )),
            version: taped.version.clone(),
        }
    }
}

/// What a tape that does not say whether scripts could run means: they
/// could, as every tape kept before it was taped was made.
fn could() -> bool {
    true
}

/// The first line of a tape: what the core started with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Start {
    /// The settings.
    pub settings: TapedSettings,
    /// How many sources of doers the core has.
    pub doers: usize,
}

/// Bytes as a tape keeps them: as text when they are UTF-8, else as base64.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Bytes {
    /// UTF-8 text.
    Text(String),
    /// Anything else.
    Base64 {
        /// The bytes in standard base64.
        base64: String,
    },
}

impl Bytes {
    /// The bytes as a tape keeps them.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Bytes {
        match std::str::from_utf8(bytes) {
            Ok(text) => Bytes::Text(text.to_owned()),
            Err(_) => Bytes::Base64 {
                base64: base64::engine::general_purpose::STANDARD.encode(bytes),
            },
        }
    }

    /// The bytes again; base64 that does not read gives none.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Bytes::Text(text) => text.as_bytes().to_vec(),
            Bytes::Base64 { base64 } => base64::engine::general_purpose::STANDARD
                .decode(base64)
                .unwrap_or_default(),
        }
    }
}

/// The kinds of error a tape names, each by its written name. A kind not
/// here is written and read as `Other`, so a name reads back as the kind it
/// was written from (`design/seams/service.md`, invariant 13).
const KINDS: [(io::ErrorKind, &str); 8] = [
    (io::ErrorKind::NotFound, "NotFound"),
    (io::ErrorKind::PermissionDenied, "PermissionDenied"),
    (io::ErrorKind::AlreadyExists, "AlreadyExists"),
    (io::ErrorKind::InvalidInput, "InvalidInput"),
    (io::ErrorKind::InvalidData, "InvalidData"),
    (io::ErrorKind::Unsupported, "Unsupported"),
    (io::ErrorKind::BrokenPipe, "BrokenPipe"),
    (io::ErrorKind::TimedOut, "TimedOut"),
];

fn kind_name(kind: io::ErrorKind) -> &'static str {
    KINDS
        .iter()
        .find(|(known, _)| *known == kind)
        .map_or("Other", |(_, name)| name)
}

fn kind_of(name: &str) -> io::ErrorKind {
    KINDS
        .iter()
        .find(|(_, known)| *known == name)
        .map_or(io::ErrorKind::Other, |(kind, _)| *kind)
}

fn answer_of<T: Serialize>(result: &io::Result<T>) -> Value {
    match result {
        Ok(value) => json!({ "ok": value }),
        Err(err) => json!({ "err": { "kind": kind_name(err.kind()), "text": err.to_string() } }),
    }
}

fn result_of<T: DeserializeOwned>(answer: Value) -> io::Result<T> {
    if let Some(ok) = answer.get("ok") {
        return serde_json::from_value(ok.clone()).map_err(|err| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the tape's answer: {err}"),
            )
        });
    }
    let kind = answer
        .pointer("/err/kind")
        .and_then(Value::as_str)
        .unwrap_or("Other");
    let text = answer
        .pointer("/err/text")
        .and_then(Value::as_str)
        .unwrap_or("");
    Err(io::Error::new(kind_of(kind), text.to_owned()))
}

/// A weave call's answer as a tape keeps it: the value itself, or the one
/// error with its reason's word and its text (`WEAVE-error`).
fn weave_answer_of<T: Serialize>(result: &Result<T, WeaveError>) -> Value {
    match result {
        Ok(value) => json!({ "ok": value }),
        Err(err) => json!({ "err": { "reason": err.reason().word(), "text": err.text() } }),
    }
}

/// The answer a replay hands back as a weave call's result.
fn weave_result_of<T: DeserializeOwned>(answer: Value) -> Result<T, WeaveError> {
    if let Some(ok) = answer.get("ok") {
        return serde_json::from_value(ok.clone()).map_err(|err| {
            WeaveError::new(Reason::Unreadable, &format!("the tape's answer: {err}"))
        });
    }
    let reason = answer
        .pointer("/err/reason")
        .and_then(Value::as_str)
        .unwrap_or("Refused");
    let text = answer
        .pointer("/err/text")
        .and_then(Value::as_str)
        .unwrap_or("");
    Err(WeaveError::new(reason_of(reason), text))
}

/// The reason a tape's word names; a word not one of [`Reason::ALL`] is
/// [`Reason::Refused`], so a tape reads back as a reason it was written from.
fn reason_of(word: &str) -> Reason {
    Reason::ALL
        .iter()
        .copied()
        .find(|reason| reason.word() == word)
        .unwrap_or(Reason::Refused)
}

/// The answers a replay hands out, by call and arguments, each in the order
/// the recording took them.
#[derive(Debug, Default)]
struct Answers(HashMap<String, VecDeque<Value>>);

fn key(call: &str, args: &Value) -> String {
    format!("{call} {args}")
}

/// The recording itself: what a core started with, and the turns it kept.
/// A `Tape` is the data; [`TapeDeck`] is the harness that records or plays it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tape {
    /// The settings and doers the recording started with.
    pub start: Start,
    /// The turns, one for each event.
    pub turns: Vec<Turn>,
}

impl Tape {
    /// A tape of `start` and `turns`.
    #[must_use]
    pub fn of(start: Start, turns: Vec<Turn>) -> Tape {
        Tape { start, turns }
    }

    /// The tape as its lines, so a diff reads it line by line.
    ///
    /// # Errors
    ///
    /// When the JSON writer refuses a value, which a tape's own values do not.
    pub fn lines(&self) -> Result<String, serde_json::Error> {
        let mut text = serde_json::to_string(&self.start)?;
        text.push('\n');
        for turn in &self.turns {
            text.push_str(&serde_json::to_string(turn)?);
            text.push('\n');
        }
        Ok(text)
    }

    /// The tape a text's lines hold.
    ///
    /// # Errors
    ///
    /// When a line is not a start or a turn.
    pub fn from_lines(text: &str) -> Result<Tape, serde_json::Error> {
        let mut lines = text.lines();
        let start = serde_json::from_str(lines.next().unwrap_or_default())?;
        let turns = lines
            .map(serde_json::from_str)
            .collect::<Result<Vec<Turn>, _>>()?;
        Ok(Tape { start, turns })
    }

    /// Each turn's outcome, as one text a diff reads turn by turn.
    ///
    /// # Errors
    ///
    /// When the JSON writer refuses a value, which a tape's own values do not.
    pub fn outcomes(&self) -> Result<String, serde_json::Error> {
        let all: Vec<Value> = self.turns.iter().map(Turn::outcome).collect();
        serde_json::to_string_pretty(&all)
    }
}

/// The deck: where the calls go, recorded as the real ports answer or
/// answered from a tape. Every `Taped…` port of one core shares one. A deck
/// records a tape or plays one.
#[derive(Clone, Debug, Default)]
pub struct TapeDeck {
    calls: Arc<Mutex<Vec<Call>>>,
    answers: Option<Arc<Mutex<Answers>>>,
}

impl TapeDeck {
    /// A tape that records what the real ports answer.
    #[must_use]
    pub fn recording() -> TapeDeck {
        TapeDeck::default()
    }

    /// A tape that answers each call from `turns`, as the recording's ports
    /// did, and records the calls the core makes now.
    #[must_use]
    pub fn replaying(turns: &[Turn]) -> TapeDeck {
        let mut answers = Answers::default();
        for call in turns.iter().flat_map(|turn| &turn.calls) {
            answers
                .0
                .entry(key(&call.call, &call.args))
                .or_default()
                .push_back(call.answer.clone());
        }
        TapeDeck {
            calls: Arc::default(),
            answers: Some(Arc::new(Mutex::new(answers))),
        }
    }

    fn is_replay(&self) -> bool {
        self.answers.is_some()
    }

    fn keep(&self, call: &str, args: Value, answer: Value) {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Call {
                call: call.to_owned(),
                args,
                answer,
            });
    }

    /// The next answer the tape holds for `call` with `args`; a call the
    /// recording never made gets an error, which the replay's diff shows.
    fn answer(&self, call: &str, args: &Value) -> Value {
        self.answers
            .as_ref()
            .and_then(|answers| {
                answers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
                    .get_mut(&key(call, args))
                    .and_then(VecDeque::pop_front)
            })
            .unwrap_or_else(|| {
                json!({ "err": { "kind": "Other", "text": format!("the tape has no answer for {call}") } })
            })
    }

    /// A call that can fail: through `real` when recording, from the tape
    /// when replaying, and kept either way.
    fn through<T, F>(&self, call: &str, args: Value, real: Option<F>) -> io::Result<T>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> io::Result<T>,
    {
        let (result, answer) = match (self.is_replay(), real) {
            (false, Some(real)) => {
                let result = real();
                let answer = answer_of(&result);
                (result, answer)
            }
            _ => {
                let answer = self.answer(call, &args);
                (result_of(answer.clone()), answer)
            }
        };
        self.keep(call, args, answer);
        result
    }

    /// A call that cannot fail: its answer kept as it is.
    fn plain<T, F>(&self, call: &str, args: Value, real: Option<F>, otherwise: T) -> T
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> T,
    {
        let value = match (self.is_replay(), real) {
            (false, Some(real)) => real(),
            _ => serde_json::from_value(self.answer(call, &args)).unwrap_or(otherwise),
        };
        let answer = serde_json::to_value(&value).unwrap_or(Value::Null);
        self.keep(call, args, answer);
        value
    }

    /// A weave call: through `real` when recording, from the tape when
    /// replaying, and kept either way. The one error is kept with its
    /// reason's word and its text, so a replay answers the same failure.
    fn through_weave<T, F>(&self, call: &str, args: Value, real: Option<F>) -> Result<T, WeaveError>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> Result<T, WeaveError>,
    {
        let (result, answer) = match (self.is_replay(), real) {
            (false, Some(real)) => {
                let result = real();
                let answer = weave_answer_of(&result);
                (result, answer)
            }
            _ => {
                let answer = self.answer(call, &args);
                (weave_result_of(answer.clone()), answer)
            }
        };
        self.keep(call, args, answer);
        result
    }

    /// The core takes `event`, and the turn holds everything that crossed
    /// its edge for it. The faults and alarms go to the turn and back to
    /// the caller, who arms the alarms.
    pub fn handle(&self, core: &mut Core, event: Event) -> Turn {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        let views = core.handle(event.clone());
        let faults = core.take_faults();
        let alarms = core.take_alarms();
        let calls = std::mem::take(&mut *self.calls.lock().unwrap_or_else(PoisonError::into_inner));
        Turn {
            event,
            calls,
            views,
            faults,
            alarms,
        }
    }
}

/// A path as a tape writes it: its parts separated by `/`, whatever
/// separator the system that wrote the tape uses, so the tape holds the
/// same text on every system, and a replay on one system finds the answers a
/// recording on another kept. Each part is written as it is, `.` and `..`
/// among them; a name that is not UTF-8 is written with the replacement
/// character. Read back, `/` separates parts on every system. The path actually used is
/// never this form: it is only the record's (`design/seams/system.md`,
/// "A path made real").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written(pub PathBuf);

impl Written {
    /// The written form of `path`: its text, with each character this
    /// system reads as a separator written as `/`.
    #[must_use]
    pub fn of(path: &Path) -> String {
        path.to_string_lossy()
            .chars()
            .map(|c| if std::path::is_separator(c) { '/' } else { c })
            .collect()
    }
}

impl Serialize for Written {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&Written::of(&self.0))
    }
}

impl<'de> Deserialize<'de> for Written {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Written, D::Error> {
        String::deserialize(from).map(|text| Written(PathBuf::from(text)))
    }
}

/// A path field of a tape's own records, in its written form ([`Written`]).
mod written {
    use super::Written;
    use serde::{Deserialize as _, Deserializer, Serializer};
    use std::path::{Path, PathBuf};

    pub(super) fn serialize<S: Serializer>(path: &Path, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&Written::of(path))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<PathBuf, D::Error> {
        Written::deserialize(from).map(|written| written.0)
    }
}

fn path(path: &Path) -> Value {
    json!(Written::of(path))
}

/// Each of `paths` in its written form.
fn written_all(paths: Vec<PathBuf>) -> Vec<Written> {
    paths.into_iter().map(Written).collect()
}

/// Each of `paths` as the path it names.
fn unwritten_all(paths: Vec<Written>) -> Vec<PathBuf> {
    paths.into_iter().map(|written| written.0).collect()
}

/// The clock, taped.
pub struct TapedClock {
    tape: TapeDeck,
    real: Option<Box<dyn Clock + Send>>,
}

impl TapedClock {
    /// The clock over `real`, or over the tape alone when none.
    #[must_use]
    pub fn new(tape: TapeDeck, real: Option<Box<dyn Clock + Send>>) -> TapedClock {
        TapedClock { tape, real }
    }
}

impl Clock for TapedClock {
    fn now(&self) -> SystemTime {
        let real = self.real.as_ref().map(|real| move || real.now());
        self.tape
            .plain("clock.now", Value::Null, real, SystemTime::UNIX_EPOCH)
    }

    fn offset(&self, at: SystemTime) -> i32 {
        let real = self.real.as_ref().map(|real| move || real.offset(at));
        self.tape.plain("clock.offset", Value::Null, real, 0)
    }
}

/// The device's files, taped.
pub struct TapedFiles {
    tape: TapeDeck,
    real: Option<Box<dyn Files + Send>>,
}

impl TapedFiles {
    /// The files over `real`, or over the tape alone when none.
    #[must_use]
    pub fn new(tape: TapeDeck, real: Option<Box<dyn Files + Send>>) -> TapedFiles {
        TapedFiles { tape, real }
    }
}

impl Files for TapedFiles {
    fn resolve(&self, at: &Path) -> io::Result<PathBuf> {
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.resolve(at).map(Written));
        self.tape
            .through::<Written, _>("files.resolve", path(at), real)
            .map(|written| written.0)
    }

    fn read(&self, at: &Path) -> io::Result<Vec<u8>> {
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.read(at).map(|bytes| Bytes::of(&bytes)));
        self.tape
            .through::<Bytes, _>("files.read", path(at), real)
            .map(|bytes| bytes.bytes())
    }

    fn size(&self, at: &Path) -> io::Result<u64> {
        let real = self.real.as_ref().map(|real| move || real.size(at));
        self.tape.through("files.size", path(at), real)
    }

    fn write(&mut self, at: &Path, bytes: &[u8]) -> io::Result<()> {
        let args = json!({ "path": Written::of(at), "bytes": Bytes::of(bytes) });
        let real = self.real.as_mut().map(|real| move || real.write(at, bytes));
        self.tape.through("files.write", args, real)
    }

    fn append(&mut self, at: &Path, bytes: &[u8]) -> io::Result<()> {
        let args = json!({ "path": Written::of(at), "bytes": Bytes::of(bytes) });
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.append(at, bytes));
        self.tape.through("files.append", args, real)
    }
}

/// The store, taped: its writes are on the tape, each entry in its written
/// form (`Entry`'s `Serialize`), and it answers its reads itself, in a replay
/// too.
pub struct TapedStore {
    tape: TapeDeck,
    real: Box<dyn Store + Send>,
}

impl TapedStore {
    /// The store over `real`.
    #[must_use]
    pub fn new(tape: TapeDeck, real: Box<dyn Store + Send>) -> TapedStore {
        TapedStore { tape, real }
    }
}

impl Store for TapedStore {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        let result = self.real.append(entry);
        // An entry the writer refuses (a time before 1970) is kept as the
        // refusal, so the tape still holds the call.
        let written = serde_json::to_value(entry)
            .unwrap_or_else(|err| json!({ "unwritten": err.to_string() }));
        self.tape.keep("store.append", written, answer_of(&result));
        result
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        self.real.entries()
    }

    fn keep_setting(&mut self, name: &str, setting: &[u8]) -> io::Result<()> {
        let result = self.real.keep_setting(name, setting);
        let args = json!({ "name": name, "setting": Bytes::of(setting) });
        self.tape
            .keep("store.keep-setting", args, answer_of(&result));
        result
    }

    fn setting(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.real.setting(name)
    }
}

/// The model host, taped.
pub struct TapedHost {
    tape: TapeDeck,
    real: Option<Box<dyn ModelHost + Send>>,
}

impl TapedHost {
    /// The host over `real`, or over the tape alone when none.
    #[must_use]
    pub fn new(tape: TapeDeck, real: Option<Box<dyn ModelHost + Send>>) -> TapedHost {
        TapedHost { tape, real }
    }
}

impl ModelHost for TapedHost {
    fn send(&mut self, message: &ToHost) -> io::Result<()> {
        let real = self.real.as_mut().map(|real| move || real.send(message));
        self.tape.through("host.send", json!(message), real)
    }
}

/// The runner of scripts, taped.
pub struct TapedRunner {
    tape: TapeDeck,
    real: Option<Box<dyn Runner + Send>>,
}

impl TapedRunner {
    /// The runner over `real`, or over the tape alone when none.
    #[must_use]
    pub fn new(tape: TapeDeck, real: Option<Box<dyn Runner + Send>>) -> TapedRunner {
        TapedRunner { tape, real }
    }
}

impl Runner for TapedRunner {
    fn start(&mut self, card: u64, id: u64, folder: &Path, words: &[String]) -> io::Result<()> {
        let args = json!({ "card": card, "id": id, "folder": Written::of(folder), "words": words });
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.start(card, id, folder, words));
        self.tape.through("runner.start", args, real)
    }
}

/// The cards' source, taped.
pub struct TapedSource {
    tape: TapeDeck,
    real: Option<Box<dyn Source + Send>>,
}

impl TapedSource {
    /// The source over `real`, or over the tape alone when none.
    #[must_use]
    pub fn new(tape: TapeDeck, real: Option<Box<dyn Source + Send>>) -> TapedSource {
        TapedSource { tape, real }
    }
}

impl Source for TapedSource {
    fn start_in(&mut self, card: u64, root: &Path) -> io::Result<()> {
        match self.real.as_mut() {
            Some(real) => real.start_in(card, root),
            None => Ok(()),
        }
    }

    fn open(&mut self, card: u64) -> io::Result<()> {
        let real = self.real.as_mut().map(|real| move || real.open(card));
        self.tape
            .through("source.open", json!({ "card": card }), real)
    }

    fn read_place(&self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.read_place(card, rel).map(Written));
        self.tape
            .through::<Written, _>(
                "source.read-place",
                json!({ "card": card, "rel": Written::of(rel) }),
                real,
            )
            .map(|written| written.0)
    }

    fn write_place(&mut self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.write_place(card, rel).map(Written));
        self.tape
            .through::<Written, _>(
                "source.write-place",
                json!({ "card": card, "rel": Written::of(rel) }),
                real,
            )
            .map(|written| written.0)
    }

    fn list(&self, card: u64, rel: &Path) -> io::Result<Vec<String>> {
        let real = self.real.as_ref().map(|real| move || real.list(card, rel));
        self.tape.through(
            "source.list",
            json!({ "card": card, "rel": Written::of(rel) }),
            real,
        )
    }

    fn files(&self, card: u64, rel: &Path) -> io::Result<Vec<PathBuf>> {
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.files(card, rel).map(written_all));
        self.tape
            .through::<Vec<Written>, _>(
                "source.files",
                json!({ "card": card, "rel": Written::of(rel) }),
                real,
            )
            .map(unwritten_all)
    }

    fn workdir(&self, card: u64) -> Option<PathBuf> {
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.workdir(card).map(Written));
        self.tape
            .plain::<Option<Written>, _>("source.workdir", json!({ "card": card }), real, None)
            .map(|written| written.0)
    }

    fn changed(&self, card: u64) -> io::Result<Vec<PathBuf>> {
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.changed(card).map(written_all));
        self.tape
            .through::<Vec<Written>, _>("source.changed", json!({ "card": card }), real)
            .map(unwritten_all)
    }

    fn land(&mut self, card: u64, what: &str) -> io::Result<Landed> {
        let real = self.real.as_mut().map(|real| move || real.land(card, what));
        self.tape
            .through("source.land", json!({ "card": card, "what": what }), real)
    }

    fn discard(&mut self, card: u64) -> io::Result<()> {
        let real = self.real.as_mut().map(|real| move || real.discard(card));
        self.tape
            .through("source.discard", json!({ "card": card }), real)
    }
}

/// The folder seam, taped.
pub struct TapedForge {
    tape: TapeDeck,
    real: Option<Box<dyn Folder + Send>>,
}

impl TapedForge {
    /// The folder seam over `real`, or over the tape alone when none.
    #[must_use]
    pub fn new(tape: TapeDeck, real: Option<Box<dyn Folder + Send>>) -> TapedForge {
        TapedForge { tape, real }
    }
}

impl Folder for TapedForge {
    fn open(&mut self, folder: &str, rev: &str, card: u64) -> io::Result<Place> {
        let args = json!({ "folder": folder, "rev": rev, "card": card });
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.open(folder, rev, card));
        self.tape.through("forge.open", args, real)
    }

    fn head(&self, folder: &str, card: u64) -> io::Result<Head> {
        let args = json!({ "folder": folder, "card": card });
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.head(folder, card));
        self.tape.through("forge.head", args, real)
    }

    fn commit(&mut self, folder: &str, card: u64, message: &str) -> io::Result<Committed> {
        let args = json!({ "folder": folder, "card": card, "message": message });
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.commit(folder, card, message));
        self.tape.through("forge.commit", args, real)
    }

    fn push(&mut self, folder: &str, card: u64, branch: &str, sha: &str) -> io::Result<()> {
        let args = json!({ "folder": folder, "card": card, "branch": branch, "sha": sha });
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.push(folder, card, branch, sha));
        self.tape.through("forge.push", args, real)
    }

    fn merge(&mut self, folder: &str, branch: &str, sha: &str) -> io::Result<Merge> {
        let args = json!({ "folder": folder, "branch": branch, "sha": sha });
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.merge(folder, branch, sha));
        self.tape.through("forge.merge", args, real)
    }

    fn diff(&self, folder: &str, card: u64) -> io::Result<String> {
        let args = json!({ "folder": folder, "card": card });
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.diff(folder, card));
        self.tape.through("forge.diff", args, real)
    }

    fn forget(&mut self, folder: &str, card: u64) -> io::Result<()> {
        let args = json!({ "folder": folder, "card": card });
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.forget(folder, card));
        self.tape.through("forge.forget", args, real)
    }

    fn observe(
        &mut self,
        folder: &str,
        after: Option<&Cursor>,
    ) -> io::Result<(Vec<OutsideEvent>, Cursor)> {
        let args = json!({ "folder": folder, "after": after });
        let real = self
            .real
            .as_mut()
            .map(|real| move || real.observe(folder, after));
        self.tape.through("forge.observe", args, real)
    }
}

/// A source of doers, taped; `index` tells the core's sources apart.
pub struct TapedDoers {
    tape: TapeDeck,
    index: usize,
    real: Option<Box<dyn DoerSource + Send>>,
}

impl TapedDoers {
    /// The doers over `real`, or over the tape alone when none.
    #[must_use]
    pub fn new(
        tape: TapeDeck,
        index: usize,
        real: Option<Box<dyn DoerSource + Send>>,
    ) -> TapedDoers {
        TapedDoers { tape, index, real }
    }
}

impl DoerSource for TapedDoers {
    fn doers(&self, slots: &Slots) -> Vec<DoerInfo> {
        let real = self.real.as_ref().map(|real| move || real.doers(slots));
        let args = json!({ "source": self.index, "slots": slots });
        self.tape.plain("doers.doers", args, real, Vec::new())
    }
}

/// The port to a running weave, taped: every one of its six calls lands on
/// the tape with its answer, and a replay answers each from the tape
/// (`WEAVE-port`, `WEAVE-calls`). A session that keeps a tape has no adapter,
/// so the recording is over whatever the composition root gave the core, and
/// a replay is over nothing.
pub struct TapedWeave {
    tape: TapeDeck,
    real: Option<Box<dyn Weave + Send>>,
}

impl TapedWeave {
    /// The weave over `real`, or over the tape alone when none.
    #[must_use]
    pub fn new(tape: TapeDeck, real: Option<Box<dyn Weave + Send>>) -> TapedWeave {
        TapedWeave { tape, real }
    }
}

impl Weave for TapedWeave {
    fn health(&self, at: &Running) -> Result<Health, WeaveError> {
        let args = serde_json::to_value(at).unwrap_or(Value::Null);
        let real = self.real.as_ref().map(|real| move || real.health(at));
        self.tape.through_weave("weave.health", args, real)
    }

    fn weave(&self, at: &Running) -> Result<Vec<u8>, WeaveError> {
        let args = serde_json::to_value(at).unwrap_or(Value::Null);
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.weave(at).map(|bytes| Bytes::of(&bytes)));
        self.tape
            .through_weave::<Bytes, _>("weave.weave", args, real)
            .map(|bytes| bytes.bytes())
    }

    fn post(&self, at: &Running, post: &Post) -> Result<String, WeaveError> {
        let args = json!({ "at": at, "post": post });
        let real = self.real.as_ref().map(|real| move || real.post(at, post));
        self.tape.through_weave("weave.post", args, real)
    }

    fn record(&self, at: &Running, id: &str) -> Result<Record, WeaveError> {
        let args = json!({ "at": at, "id": id });
        let real = self.real.as_ref().map(|real| move || real.record(at, id));
        self.tape.through_weave("weave.read", args, real)
    }

    fn patch(&self, at: &Running, id: &str, patch: &Fields) -> Result<Record, WeaveError> {
        let args = json!({ "at": at, "id": id, "patch": patch });
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.patch(at, id, patch));
        self.tape.through_weave("weave.patch", args, real)
    }

    fn records(&self, at: &Running, state: &str) -> Result<Vec<Record>, WeaveError> {
        let args = json!({ "at": at, "state": state });
        let real = self
            .real
            .as_ref()
            .map(|real| move || real.records(at, state));
        self.tape.through_weave("weave.records", args, real)
    }
}

impl TapeDeck {
    /// The same ports, each taped on this deck, over the real ones: recording.
    #[must_use]
    pub fn recording_ports(&self, ports: Ports) -> Ports {
        Ports {
            store: Box::new(TapedStore::new(self.clone(), ports.store)),
            clock: Box::new(TapedClock::new(self.clone(), Some(ports.clock))),
            files: Box::new(TapedFiles::new(self.clone(), Some(ports.files))),
            host: Box::new(TapedHost::new(self.clone(), Some(ports.host))),
            source: Box::new(TapedSource::new(self.clone(), Some(ports.source))),
            runner: Box::new(TapedRunner::new(self.clone(), Some(ports.runner))),
            forge: Box::new(TapedForge::new(self.clone(), Some(ports.forge))),
            probe: Box::new(crate::fakes::FakeProbe::new()),
            mail: Box::new(crate::fakes::FakeMail::new()),
            notify: Box::new(crate::fakes::FakeNotify::new()),
            doers: ports
                .doers
                .into_iter()
                .enumerate()
                .map(|(index, doers)| {
                    Box::new(TapedDoers::new(self.clone(), index, Some(doers)))
                        as Box<dyn DoerSource + Send>
                })
                .collect(),
        }
    }

    /// The same ports, each taped on this deck, over `store` alone: replaying.
    /// The store is the one port a replay does not answer from the tape.
    #[must_use]
    pub fn replaying_ports(&self, store: Box<dyn Store + Send>, doers: usize) -> Ports {
        Ports {
            store: Box::new(TapedStore::new(self.clone(), store)),
            clock: Box::new(TapedClock::new(self.clone(), None)),
            files: Box::new(TapedFiles::new(self.clone(), None)),
            host: Box::new(TapedHost::new(self.clone(), None)),
            source: Box::new(TapedSource::new(self.clone(), None)),
            runner: Box::new(TapedRunner::new(self.clone(), None)),
            forge: Box::new(TapedForge::new(self.clone(), None)),
            probe: Box::new(crate::fakes::FakeProbe::new()),
            mail: Box::new(crate::fakes::FakeMail::new()),
            notify: Box::new(crate::fakes::FakeNotify::new()),
            doers: (0..doers)
                .map(|index| {
                    Box::new(TapedDoers::new(self.clone(), index, None))
                        as Box<dyn DoerSource + Send>
                })
                .collect(),
        }
    }
}

impl TapeDeck {
    /// Plays a tape's events into a fresh core that starts with `start`'s
    /// settings and `store`, every other port answered from the tape, and
    /// gives the turns the core takes now. A turn whose [`Turn::outcome`]
    /// differs from the tape's is where the core changed.
    #[must_use]
    pub fn play(start: &Start, store: Box<dyn Store + Send>, turns: &[Turn]) -> Vec<Turn> {
        let deck = TapeDeck::replaying(turns);
        let ports = deck.replaying_ports(store, start.doers);
        let mut core = Core::new(ports, Settings::from(&start.settings));
        // The weave port is set beside the ports, not among them, so a replay
        // answers its calls from the tape as the recording kept them.
        core.set_weave(Box::new(TapedWeave::new(deck.clone(), None)));
        turns
            .iter()
            .map(|turn| deck.handle(&mut core, turn.event.clone()))
            .collect()
    }
}
