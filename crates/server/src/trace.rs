// SPDX-License-Identifier: LicenseRef-Proprietary
//! The trace: the log's events for everything that goes into the core and
//! everything the core does through its ports, so one card can be followed
//! from the person's intent to its run's end.
//!
//! The core crate logs nothing and has no port for a log. The program sees
//! every event before the core does ([`Tracer::taken`]), and every step the
//! core takes outside itself goes through a port, which the composition
//! root wraps ([`TracedHost`], [`TracedSource`], [`TracedRunner`]).
//!
//! Two spans tie the lines together. A `run` span opens when a run starts,
//! with the card and a trace id, and closes when it settles. A `handle` span
//! covers the core's handling of one event, inside the run's span when the
//! event belongs to a run; every line written while the core handles it
//! names it. Each line of a run also carries `card` and `trace` itself.

use crate::log::{CORE, HOST, NETWORK, RUNNER, SOURCE, words};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use thread_flow_ports::host::{FromHost, Model, Outcome, ToHost};
use thread_flow_ports::{Landed, ModelHost, Runner, Source};
use thread_flow_protocol::{Fault, Intent};
use thread_flow_service::core::Event;
use thread_flow_service::runs::{card_of, run_id};
use tracing::{Span, info_span};

/// Writes one trace line: the level, target, event, and fields it is
/// given, and the file and line of this call. The site is the macro's,
/// never a field a model chose; a test can read it, and the program's
/// source uses no plain tracing macro for a trace line.
macro_rules! wrote {
    ($level:ident, target: $target:expr, event = $event:expr, $($fields:tt)*) => {
        tracing::$level!(
            target: $target,
            event = $event,
            file = file!(),
            line = line!(),
            $($fields)*
        )
    };
    ($level:ident, target: $target:expr, event = $event:expr) => {
        tracing::$level!(
            target: $target,
            event = $event,
            file = file!(),
            line = line!()
        )
    };
}

pub(crate) use wrote;

/// The most questions and scripts the tracer times at once; one past it
/// is logged without its time (the spec's `runtime-bounded-resources`).
pub const TIMED_MOST: usize = 1024;

/// The most bytes of a name the host or a screen chose that a line holds.
pub const NAME_BYTES: usize = 256;

/// A run the tracer follows.
struct Live {
    trace: String,
    started: Instant,
    span: Span,
}

/// A question that waits for its answer.
struct Asked {
    run: String,
    kind: String,
    at: Instant,
}

#[derive(Default)]
struct State {
    /// The live runs, by run id.
    runs: HashMap<String, Live>,
    /// The questions that wait, by id.
    asked: HashMap<u64, Asked>,
    /// The scripts that run, by card and question id.
    scripts: HashMap<(u64, u64), Instant>,
    /// The traces made so far, for an id when the system gives no
    /// randomness.
    made: u64,
}

impl State {
    /// The trace id of a live run.
    fn trace(&self, run: &str) -> Option<&str> {
        self.runs.get(run).map(|live| live.trace.as_str())
    }
}

/// A new trace id: 16 bytes from the system's randomness as 32 hex
/// characters, the size of a W3C Trace Context trace id.
fn new_trace(made: u64) -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // An id that only counts still tells this program's runs apart.
        bytes[8..].copy_from_slice(&made.to_be_bytes());
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The value of `key` in a value's JSON, as a word; empty when it has none.
fn word(value: &impl Serialize, key: &str) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|json| json.get(key).and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default()
}

/// `text` cut to [`NAME_BYTES`], at a character's edge.
fn cut(text: &str) -> &str {
    let mut end = text.len().min(NAME_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// An I/O error's kind, as the log names it.
fn kind_of(err: &io::Error) -> String {
    err.kind().to_string()
}

/// What an intent's line may hold: its kind, its card, and the words the
/// protocol defines. Never what the person wrote.
struct IntentWords {
    kind: String,
    card: Option<u64>,
    view: Option<String>,
    action: Option<String>,
    decision: Option<String>,
    doer: Option<String>,
}

fn intent_words(intent: &Intent) -> IntentWords {
    let json = serde_json::to_value(intent).unwrap_or(Value::Null);
    let at = |path: &[&str]| path.iter().try_fold(&json, |value, key| value.get(key));
    let text = |path: &[&str]| at(path).and_then(Value::as_str).map(str::to_owned);
    IntentWords {
        kind: text(&["kind"]).unwrap_or_default(),
        card: at(&["card"])
            .or_else(|| at(&["view", "number"]))
            .and_then(Value::as_u64),
        view: text(&["view", "kind"]),
        action: text(&["action"]),
        decision: text(&["decision"]),
        doer: text(&["doer"]),
    }
}

/// The model's name: `PROVIDER/MODEL`.
#[must_use]
pub fn model_name(model: &Model) -> String {
    format!("{}/{}", model.provider, model.model)
}

/// Writes the trace. Every copy shares one state.
#[derive(Clone, Default)]
pub struct Tracer {
    state: Arc<Mutex<State>>,
}

impl Tracer {
    /// A tracer that follows no run yet.
    #[must_use]
    pub fn new() -> Tracer {
        Tracer::default()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the lines of an event on its way into the core, and gives
    /// the span the core handles it in: inside its run's span when it
    /// belongs to a run.
    #[must_use]
    pub fn taken(&self, event: &Event) -> Span {
        let mut state = self.state();
        let (kind, run) = match event {
            Event::Intent(intent) => (word(intent, "kind"), None),
            Event::Host(record) => (word(record, "t"), Self::run_of(record)),
            Event::Ran { card, .. } => (String::from("ran"), Some(run_id(*card))),
            Event::Due { card } => (String::from("due"), Some(run_id(*card))),
            Event::Outside(event) => (event.kind.word().to_owned(), None),
            Event::Poll => (String::from("poll"), None),
            Event::Record(_) => (String::from("weave-read"), None),
        };
        let parent = run
            .as_deref()
            .and_then(|run| state.runs.get(run))
            .map(|live| live.span.clone());
        let span = match parent {
            Some(parent) => {
                info_span!(target: CORE, parent: &parent, "handle", kind = kind.as_str())
            }
            None => info_span!(target: CORE, parent: None, "handle", kind = kind.as_str()),
        };
        span.in_scope(|| match event {
            Event::Intent(intent) => Self::intent(intent),
            Event::Host(record) => Self::host_record(&mut state, record),
            Event::Due { card } => {
                // A run's alarm went off; the core looks at its own clock.
                let trace = state.trace(&run_id(*card));
                wrote!(debug, target: CORE, event = "alarm.taken", card, trace);
            }
            Event::Outside(event) => {
                wrote!(info,
                    target: CORE,
                    event = "outside.taken",
                    folder = event.folder.as_str(),
                    fact = event.kind.word(),
                    fact.id = event.external_id.as_str(),
                    fact.sha = event.sha(),
                );
            }
            Event::Poll => {
                wrote!(debug, target: CORE, event = "outside.polled");
            }
            Event::Record(read) => {
                // The state's name and the fields are a weave's words, and
                // stay out of the line.
                wrote!(debug,
                    target: CORE,
                    event = "weave.read",
                    card = read.card,
                    seen = read.seen.word(),
                );
            }
            Event::Ran { card, id, outcome } => {
                let ms = state.scripts.remove(&(*card, *id)).map(millis);
                let code = match outcome {
                    Outcome::Ran { code, .. } => *code,
                    _ => None,
                };
                let run = run_id(*card);
                wrote!(info,
                    target: RUNNER,
                    event = "script.ended",
                    card,
                    trace = state.trace(&run),
                    id,
                    ending = word(outcome, "kind").as_str(),
                    code,
                    ms,
                );
            }
        });
        span
    }

    /// An HTTP request a run's model made, as one network line with the
    /// run's card and trace, in the run's span; never a header, a query
    /// string or a body.
    pub fn sent(&self, run: &str, sent: &crate::inner::network::Sent) {
        let state = self.state();
        let span = state.runs.get(run).map(|live| live.span.clone());
        let line = || {
            wrote!(info,
                target: NETWORK,
                event = "net.request.sent",
                http.request.method = cut(&sent.method),
                server.address = cut(&sent.host),
                server.port = sent.port,
                url.path = cut(&sent.path),
                http.response.status_code = sent.status,
                "error.type" = sent.error.as_deref().map(cut),
                ms = sent.ms,
                card = card_of(run),
                trace = state.trace(run),
            );
        };
        match span {
            Some(span) => span.in_scope(line),
            None => line(),
        }
    }

    /// The run a record from the host belongs to.
    fn run_of(record: &FromHost) -> Option<String> {
        match record {
            FromHost::Ask { run, .. }
            | FromHost::Entry { run, .. }
            | FromHost::Partial { run, .. }
            | FromHost::Used { run, .. }
            | FromHost::Settled { run, .. } => Some(run.clone()),
            FromHost::Fault { run, .. } => run.clone(),
            FromHost::Ready { .. } => None,
        }
    }

    fn intent(intent: &Intent) {
        let said = intent_words(intent);
        let IntentWords {
            kind,
            card,
            view,
            action,
            decision,
            doer,
        } = &said;
        let (kind, view, action, decision, doer) = (
            kind.as_str(),
            view.as_deref(),
            action.as_deref(),
            decision.as_deref(),
            doer.as_deref(),
        );
        // A screen asks for its view often, and that changes nothing.
        if matches!(intent, Intent::Show { .. }) {
            wrote!(debug, target: CORE, event = "intent.taken", kind, card, view);
        } else {
            wrote!(info, target: CORE, event = "intent.taken", kind, card, view, action, decision, doer);
        }
    }

    fn host_record(state: &mut State, record: &FromHost) {
        let kind = word(record, "t");
        match record {
            FromHost::Ready { versions } => {
                state.runs.clear();
                state.asked.clear();
                wrote!(info, target: HOST, event = "host.ready", versions = cut(versions));
            }
            FromHost::Ask { id, run, question } => {
                let kind = word(question, "kind");
                if state.asked.len() < TIMED_MOST {
                    let asked = Asked {
                        run: run.clone(),
                        kind: kind.clone(),
                        at: Instant::now(),
                    };
                    state.asked.insert(*id, asked);
                }
                wrote!(debug,
                    target: HOST,
                    event = "question.asked",
                    card = card_of(run),
                    trace = state.trace(run),
                    id,
                    kind = kind.as_str(),
                );
            }
            FromHost::Settled {
                run,
                ending,
                spent_ms,
            } => {
                let live = state.runs.remove(run);
                state.asked.retain(|_, asked| asked.run != *run);
                let trace = live.as_ref().map(|live| live.trace.as_str());
                wrote!(info,
                    target: HOST,
                    event = "run.settled",
                    card = card_of(run),
                    trace,
                    ending = word(ending, "kind").as_str(),
                    spent_ms,
                    ms = live.as_ref().map(|live| millis(live.started)),
                );
            }
            FromHost::Entry { run, .. }
            | FromHost::Partial { run, .. }
            | FromHost::Used { run, .. }
            | FromHost::Fault { run: Some(run), .. } => {
                wrote!(debug,
                    target: HOST,
                    event = "host.record",
                    card = card_of(run),
                    trace = state.trace(run),
                    kind = kind.as_str(),
                );
            }
            FromHost::Fault { run: None, .. } => {
                wrote!(debug, target: HOST, event = "host.record", kind = kind.as_str());
            }
        }
    }

    /// A fault the core made: where and on which card, as an error, and
    /// its words, which a person or a model may have written, only in a
    /// verbose log.
    pub fn fault(&self, fault: &Fault) {
        let state = self.state();
        let part = word(&serde_json::json!({ "part": fault.part }), "part");
        let trace = fault.card.and_then(|card| state.trace(&run_id(card)));
        let text = words(fault.text.as_str());
        wrote!(error,
            target: CORE,
            event = "fault",
            "in" = part.as_str(),
            card = fault.card,
            trace,
            text,
        );
    }

    /// The core sent the host a record, and `sent` is how that went.
    fn told_host(&self, message: &ToHost, sent: &io::Result<()>) {
        let mut state = self.state();
        let failed = sent.as_ref().err().map(kind_of);
        let failed = failed.as_deref();
        match message {
            ToHost::Run {
                run,
                model,
                tools,
                entries,
                ..
            } => {
                if sent.is_ok() {
                    state.made += 1;
                    let trace = new_trace(state.made);
                    let card = card_of(run);
                    // A run's span stands on its own: it outlives the
                    // event that started it.
                    let span =
                        info_span!(target: CORE, parent: None, "run", card, trace = trace.as_str());
                    let live = Live {
                        trace,
                        started: Instant::now(),
                        span,
                    };
                    state.runs.insert(run.clone(), live);
                }
                let model = model_name(model);
                let (card, trace) = (card_of(run), state.trace(run));
                let (model, tools, entries) =
                    (cut(&model), tools.len() as u64, entries.len() as u64);
                if sent.is_ok() {
                    wrote!(info, target: CORE, event = "run.started", card, trace, model, tools, entries);
                } else {
                    wrote!(warn, target: CORE, event = "run.started", card, trace, model, tools, entries, failed);
                }
            }
            ToHost::Reply { id, outcome } => {
                let asked = state.asked.remove(id);
                let run = asked
                    .as_ref()
                    .map(|asked| asked.run.clone())
                    .unwrap_or_default();
                let error = match outcome {
                    Outcome::Failed { error, .. } => {
                        Some(word(&serde_json::json!({ "e": error }), "e"))
                    }
                    _ => None,
                };
                let (card, trace) = (card_of(&run), state.trace(&run));
                let kind = asked.as_ref().map(|asked| asked.kind.as_str());
                let outcome = word(outcome, "kind");
                let (outcome, error) = (outcome.as_str(), error.as_deref());
                let ms = asked.as_ref().map(|asked| millis(asked.at));
                if sent.is_ok() {
                    wrote!(debug, target: CORE, event = "question.answered", card, trace, id, kind, outcome, error, ms);
                } else {
                    wrote!(warn, target: CORE, event = "question.answered", card, trace, id, kind, outcome, error, ms, failed);
                }
            }
            ToHost::Stop { run } => {
                let (card, trace) = (card_of(run), state.trace(run));
                if sent.is_ok() {
                    wrote!(info, target: CORE, event = "run.stop.sent", card, trace);
                } else {
                    wrote!(warn, target: CORE, event = "run.stop.sent", card, trace, failed);
                }
            }
        }
    }

    /// The `card` and `trace` of a card's run, for a line of its source or
    /// its scripts.
    fn of_card(&self, card: u64) -> (u64, Option<String>) {
        let state = self.state();
        (card, state.trace(&run_id(card)).map(str::to_owned))
    }
}

/// The model host's port, with a line for every record the core sends.
pub struct TracedHost<T: ModelHost + ?Sized> {
    inner: Box<T>,
    tracer: Tracer,
}

impl<T: ModelHost + ?Sized> TracedHost<T> {
    /// `inner`, traced.
    #[must_use]
    pub fn new(inner: Box<T>, tracer: Tracer) -> TracedHost<T> {
        TracedHost { inner, tracer }
    }
}

impl<T: ModelHost + ?Sized> ModelHost for TracedHost<T> {
    fn send(&mut self, message: &ToHost) -> io::Result<()> {
        let sent = self.inner.send(message);
        self.tracer.told_host(message, &sent);
        sent
    }
}

/// The cards' source, with a line when a card's place opens, and when a
/// change lands or is discarded.
pub struct TracedSource<T: Source + ?Sized> {
    inner: Box<T>,
    tracer: Tracer,
}

impl<T: Source + ?Sized> TracedSource<T> {
    /// `inner`, traced.
    #[must_use]
    pub fn new(inner: Box<T>, tracer: Tracer) -> TracedSource<T> {
        TracedSource { inner, tracer }
    }
}

impl<T: Source + ?Sized> Source for TracedSource<T> {
    fn start_in(&mut self, card: u64, root: &Path) -> io::Result<()> {
        self.inner.start_in(card, root)
    }

    fn open(&mut self, card: u64) -> io::Result<()> {
        let opened = self.inner.open(card);
        let (card, trace) = self.tracer.of_card(card);
        let trace = trace.as_deref();
        let text = opened.as_ref().err().and_then(|err| words(err.to_string()));
        let text = text.as_deref();
        match &opened {
            Ok(()) => wrote!(debug, target: SOURCE, event = "source.opened", card, trace),
            Err(err) => wrote!(warn,
                target: SOURCE,
                event = "source.opened",
                card,
                trace,
                failed = kind_of(err).as_str(),
                text,
            ),
        }
        opened
    }

    fn read_place(&self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        self.inner.read_place(card, rel)
    }

    fn write_place(&mut self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        self.inner.write_place(card, rel)
    }

    fn list(&self, card: u64, rel: &Path) -> io::Result<Vec<String>> {
        self.inner.list(card, rel)
    }

    fn files(&self, card: u64, rel: &Path) -> io::Result<Vec<PathBuf>> {
        self.inner.files(card, rel)
    }

    fn workdir(&self, card: u64) -> Option<PathBuf> {
        self.inner.workdir(card)
    }

    fn changed(&self, card: u64) -> io::Result<Vec<PathBuf>> {
        self.inner.changed(card)
    }

    fn land(&mut self, card: u64, what: &str) -> io::Result<Landed> {
        let landed = self.inner.land(card, what);
        let (card, trace) = self.tracer.of_card(card);
        let trace = trace.as_deref();
        let text = landed.as_ref().err().and_then(|err| words(err.to_string()));
        let text = text.as_deref();
        match &landed {
            Ok(Landed::Nothing) => {
                wrote!(info, target: SOURCE, event = "source.landed", card, trace, ending = "nothing");
            }
            Ok(Landed::Landed(sha)) => wrote!(info,
                target: SOURCE,
                event = "source.landed",
                card,
                trace,
                ending = "landed",
                sha,
            ),
            Ok(Landed::Conflict(files)) => wrote!(info,
                target: SOURCE,
                event = "source.landed",
                card,
                trace,
                ending = "conflict",
                conflicts = files.len() as u64,
            ),
            Err(err) => wrote!(warn,
                target: SOURCE,
                event = "source.landed",
                card,
                trace,
                failed = kind_of(err).as_str(),
                text,
            ),
        }
        landed
    }

    fn discard(&mut self, card: u64) -> io::Result<()> {
        let discarded = self.inner.discard(card);
        let (card, trace) = self.tracer.of_card(card);
        let trace = trace.as_deref();
        let text = discarded
            .as_ref()
            .err()
            .and_then(|err| words(err.to_string()));
        let text = text.as_deref();
        match &discarded {
            Ok(()) => wrote!(info, target: SOURCE, event = "source.discarded", card, trace),
            Err(err) => wrote!(warn,
                target: SOURCE,
                event = "source.discarded",
                card,
                trace,
                failed = kind_of(err).as_str(),
                text,
            ),
        }
        discarded
    }
}

/// The scripts' runner, with a line when a script starts. Its end comes
/// back as an event, which [`Tracer::taken`] writes.
pub struct TracedRunner<T: Runner + ?Sized> {
    inner: Box<T>,
    tracer: Tracer,
}

impl<T: Runner + ?Sized> TracedRunner<T> {
    /// `inner`, traced.
    #[must_use]
    pub fn new(inner: Box<T>, tracer: Tracer) -> TracedRunner<T> {
        TracedRunner { inner, tracer }
    }
}

impl<T: Runner + ?Sized> Runner for TracedRunner<T> {
    fn start(&mut self, card: u64, id: u64, folder: &Path, said: &[String]) -> io::Result<()> {
        let started = self.inner.start(card, id, folder, said);
        if started.is_ok() {
            let mut state = self.tracer.state();
            if state.scripts.len() < TIMED_MOST {
                state.scripts.insert((card, id), Instant::now());
            }
        }
        let (card, trace) = self.tracer.of_card(card);
        let trace = trace.as_deref();
        // A script's words are the person's, from the card.
        let command = words(said.join(" "));
        let command = command.as_deref();
        let text = started
            .as_ref()
            .err()
            .and_then(|err| words(err.to_string()));
        let text = text.as_deref();
        match &started {
            Ok(()) => {
                wrote!(info, target: RUNNER, event = "script.started", card, trace, id, words = command)
            }
            Err(err) => wrote!(warn,
                target: RUNNER,
                event = "script.started",
                card,
                trace,
                id,
                words = command,
                failed = kind_of(err).as_str(),
                text,
            ),
        }
        started
    }
}
