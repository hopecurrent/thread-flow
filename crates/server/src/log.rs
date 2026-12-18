// SPDX-License-Identifier: LicenseRef-Proprietary
//! The program's log, on `tracing`: each
//! thing that happened is one event, and `tracing-subscriber` writes it as
//! one JSON object on a line, to standard error and to a file for each day
//! in the data folder (`tracing-appender`). The log is for whoever finds a
//! fault afterwards, from the lines alone: a person, a session, or one of
//! thread-flow's characters. What goes wrong also reaches the screens, as a
//! fault (`thread_flow_protocol::Fault`), and the log repeats it.
//!
//! Every event has a field `event`, a fixed name that never holds data, and
//! a target naming the part it came from ([`PROGRAM`] and the rest). Its
//! spans name the run it belongs to and the event the core was handling.
//! Nothing a person or a model wrote goes in a line below
//! [`Level::Verbose`]: such a field passes through [`words`].

use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use tracing::Subscriber;
use tracing_appender::rolling::{self, RollingFileAppender};
use tracing_subscriber::Registry;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::writer::MakeWriterExt as _;
use tracing_subscriber::layer::SubscriberExt as _;

/// How much the log says. A log shows its own level and every level
/// before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Something went wrong.
    Error,
    /// Something is off, and the program went on.
    Warn,
    /// What the program did: it started, it listens, a run ended.
    Info,
    /// Everything else, with the words a person or a model wrote; the
    /// library's `DEBUG`.
    Verbose,
}

impl Level {
    /// The level a command line names; none for any other word.
    #[must_use]
    pub fn named(name: &str) -> Option<Level> {
        match name {
            "error" => Some(Level::Error),
            "warn" => Some(Level::Warn),
            "info" => Some(Level::Info),
            "verbose" => Some(Level::Verbose),
            _ => None,
        }
    }

    /// The level's word on a command line.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Info => "info",
            Level::Verbose => "verbose",
        }
    }

    /// The library's filter for this level.
    #[must_use]
    pub fn filter(self) -> LevelFilter {
        match self {
            Level::Error => LevelFilter::ERROR,
            Level::Warn => LevelFilter::WARN,
            Level::Info => LevelFilter::INFO,
            Level::Verbose => LevelFilter::DEBUG,
        }
    }
}

/// The target of the program's own events: its start, its stop.
pub const PROGRAM: &str = "program";
/// The target of the core's events, seen at its ports and its events.
pub const CORE: &str = "core";
/// The target of the protocol's events: the listener the screens use.
pub const PROTOCOL: &str = "protocol";
/// The target of the model host's and its supervisor's events.
pub const HOST: &str = "host";
/// The target of the cards' source.
pub const SOURCE: &str = "source";
/// The target of the runner of the cards' scripts.
pub const RUNNER: &str = "runner";
/// The target of network accesses, written only with `--network`.
pub const NETWORK: &str = "network";

/// Whether the log holds network accesses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trace {
    /// The program's events alone.
    Events,
    /// The program's events and every network access.
    WithNetwork,
}

impl Trace {
    /// The word for it in the log.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Trace::Events => "events",
            Trace::WithNetwork => "network",
        }
    }
}

/// `text` when the log shows [`Level::Verbose`], else none, so a field of
/// what a person or a model wrote is left out of every other line.
///
/// The log's filter covers the whole subscriber (see [`subscriber`]), so
/// this check leaves nothing behind for the next event.
#[must_use]
pub fn words<T>(text: T) -> Option<T> {
    tracing::enabled!(tracing::Level::DEBUG).then_some(text)
}

/// The crates the model host runs on, whose own
/// events the log shows only as warnings or errors: their lower levels can
/// carry what a model or a person wrote, outside `words`.
pub const RIG_TARGETS: [&str; 6] = [
    "rig_core",
    "rig_agent",
    "rig_tools",
    "rig_http",
    "rig_reqwest",
    "rig_memory",
];

/// The events a log shows: every target at `level`, rig's at `warn` at
/// most, and network accesses at `info` when `trace` asks for them and
/// `level` shows `info`.
#[must_use]
pub fn filter(level: Level, trace: Trace) -> Targets {
    let network = match trace {
        Trace::WithNetwork => level.filter().min(LevelFilter::INFO),
        Trace::Events => LevelFilter::OFF,
    };
    let rig = level.filter().min(LevelFilter::WARN);
    RIG_TARGETS.iter().fold(
        Targets::new()
            .with_default(level.filter())
            .with_target(NETWORK, network),
        |targets, target| targets.with_target(*target, rig),
    )
}

/// The log's file, filled once the data folder is there: until then, and
/// when the folder cannot be made, the lines go to standard error alone.
#[derive(Clone, Default)]
pub struct FileSlot(Arc<Mutex<Option<Box<dyn Write + Send>>>>);

impl FileSlot {
    /// Writes every later line to `file` as well.
    pub fn fill(&self, file: Box<dyn Write + Send>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
    }
}

/// One line on its way into the slot.
pub struct SlotWriter(Arc<Mutex<Option<Box<dyn Write + Send>>>>);

impl Write for SlotWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            Some(file) => file.write(bytes),
            None => Ok(bytes.len()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

impl<'a> MakeWriter<'a> for FileSlot {
    type Writer = SlotWriter;

    fn make_writer(&'a self) -> SlotWriter {
        SlotWriter(Arc::clone(&self.0))
    }
}

/// The log's subscriber: each event as one JSON object on a line, its
/// fields at the top, with the span it happened in and every span around
/// it, written to `out` and to `file`, filtered by [`filter`].
pub fn subscriber<W>(level: Level, trace: Trace, out: W, file: FileSlot) -> impl Subscriber
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let lines = tracing_subscriber::fmt::layer()
        .json()
        .flatten_event(true)
        .with_current_span(true)
        .with_span_list(true)
        .with_writer(out.and(file));
    // A filter on the whole subscriber, not on the layer: a layer's own
    // filter keeps a note for each thread that `words` would leave stale,
    // and an event then goes missing.
    Registry::default().with(filter(level, trace)).with(lines)
}

/// The folder of the log's files, in the data folder. Only the person's
/// account may open it, since a verbose log holds what the person wrote.
pub const LOG_FOLDER: &str = "logs";

/// The start of each file's name; the day, in UTC, follows it.
pub const LOG_PREFIX: &str = "log";

/// The end of each file's name.
pub const LOG_SUFFIX: &str = "jsonl";

/// The days of the log kept, today's among them; the oldest file goes
/// when a new day's file starts.
pub const DAYS_KEPT: usize = 7;

/// The log's files in `folder`: one for each day in UTC, named
/// `log.YYYY-MM-DD.jsonl`, with the newest [`DAYS_KEPT`] kept
/// (`LOG-stream`, `tracing-appender`). A second start on the same day adds
/// to that day's file. The folder is made, and closed to every account but
/// the person's.
///
/// # Errors
///
/// When the device refuses the folder or the file.
pub fn daily(folder: &Path) -> io::Result<RollingFileAppender> {
    thread_flow_system::make_private_folder(folder)?;
    keep_newest_days(folder);
    rolling::Builder::new()
        .rotation(rolling::Rotation::DAILY)
        .filename_prefix(LOG_PREFIX)
        .filename_suffix(LOG_SUFFIX)
        .max_log_files(DAYS_KEPT)
        .build(folder)
        .map_err(io::Error::other)
}

/// Removes the log's files in `folder` but the newest [`DAYS_KEPT`] less
/// one, the newest by the day in their names, before a start opens today's
/// (`LOG-stream`). The appender removes the oldest by when the system says
/// each file was made, which is the order of the days only while each file
/// was made on its own day: files made in one instant, or copied, or
/// brought back, are made in another order, or at a time no system tells
/// apart, and the appender then keeps the wrong days. It keeps that order
/// at each new day of a run, when the file it makes is the newest by both.
/// A file that cannot be removed is left; the log goes on.
fn keep_newest_days(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut days: Vec<std::path::PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(a_days_file)
        })
        .collect();
    // `YYYY-MM-DD` sorts as the days do.
    days.sort();
    let gone = days.len().saturating_sub(DAYS_KEPT - 1);
    for path in days.iter().take(gone) {
        drop(std::fs::remove_file(path));
    }
}

/// Whether `name` is a name the log gives a day's file:
/// `log.YYYY-MM-DD.jsonl`.
fn a_days_file(name: &str) -> bool {
    name.strip_prefix(LOG_PREFIX)
        .and_then(|rest| rest.strip_prefix('.'))
        .and_then(|rest| rest.strip_suffix(LOG_SUFFIX))
        .and_then(|rest| rest.strip_suffix('.'))
        .is_some_and(|day| {
            day.len() == 10
                && day.char_indices().all(|(at, one)| match at {
                    4 | 7 => one == '-',
                    _ => one.is_ascii_digit(),
                })
        })
}
