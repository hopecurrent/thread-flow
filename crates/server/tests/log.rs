// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The program's log (`src/log.rs`): the four levels, what each shows, the
//! network trace, the words of a person or a model, and the files, a day
//! each.

mod common;

use common::{Kept, Scratch, capture};
use serde_json::Value;
use std::fs;
use std::io::Write;
use thread_flow_server::log::{
    CORE, DAYS_KEPT, FileSlot, LOG_FOLDER, LOG_PREFIX, LOG_SUFFIX, Level, NETWORK, Trace, daily,
    subscriber, words,
};
use tracing::level_filters::LevelFilter;
use tracing::{debug, error, info, warn};
use tracing_subscriber::fmt::MakeWriter as _;

/// The log knows four levels (`LOG-levels`).
#[test]
fn the_levels_go_from_error_to_verbose() {
    assert!(Level::Error < Level::Warn);
    assert!(Level::Warn < Level::Info);
    assert!(Level::Info < Level::Verbose);
}

#[test]
fn a_level_is_named_by_its_word_and_by_no_other() {
    [
        ("error", Level::Error),
        ("warn", Level::Warn),
        ("info", Level::Info),
        ("verbose", Level::Verbose),
    ]
    .into_iter()
    .for_each(|(word, level)| {
        assert_eq!(Level::named(word), Some(level));
        assert_eq!(level.word(), word);
    });
    ["", "Error", "debug", "trace", "info "]
        .into_iter()
        .for_each(|word| {
            assert_eq!(Level::named(word), None, "{word:?}");
        });
}

#[test]
fn each_level_is_the_librarys_filter_of_the_same_name_and_verbose_is_debug() {
    assert_eq!(Level::Error.filter(), LevelFilter::ERROR);
    assert_eq!(Level::Warn.filter(), LevelFilter::WARN);
    assert_eq!(Level::Info.filter(), LevelFilter::INFO);
    assert_eq!(Level::Verbose.filter(), LevelFilter::DEBUG);
}

/// Each line is one JSON object with `timestamp`, `level`, `event`, and `target` at the
/// top and the event's fields beside them (`LOG-line`, `LOG-fields`).
#[test]
fn a_line_is_one_json_object_with_its_time_level_event_target_and_fields_at_the_top() {
    let kept = capture(Level::Info, Trace::Events);
    info!(target: CORE, event = "run.started", card = 3_u64);
    let lines = kept.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = kept.last();
    assert_eq!(line["level"], "INFO");
    assert_eq!(line["event"], "run.started");
    assert_eq!(line["target"], "core");
    assert_eq!(line["card"], 3);
    let time = line["timestamp"].as_str().expect("a line has its time");
    assert!(time.ends_with('Z'), "{time}");
}

/// A field's text never ends the line early (`LOG-line`).
#[test]
fn a_line_stays_one_line_whatever_its_text_holds() {
    let kept = capture(Level::Info, Trace::Events);
    let text = "one\ntwo \"quoted\" \u{1b}[31m";
    info!(target: CORE, event = "note", text);
    assert_eq!(kept.lines().len(), 1);
    assert_eq!(kept.last()["text"], text);
}

/// The levels of the lines a log of `most` writes when one event of each
/// level comes.
fn shown(most: Level) -> Vec<Value> {
    let kept = capture(most, Trace::Events);
    error!(target: CORE, event = "e");
    warn!(target: CORE, event = "w");
    info!(target: CORE, event = "i");
    debug!(target: CORE, event = "d");
    kept.read()
        .into_iter()
        .map(|line| line["level"].clone())
        .collect()
}

/// A level shows itself and every level before it (`LOG-levels`).
#[test]
fn a_log_shows_its_own_level_and_every_level_before_it() {
    assert_eq!(shown(Level::Error), ["ERROR"]);
    assert_eq!(shown(Level::Warn), ["ERROR", "WARN"]);
    assert_eq!(shown(Level::Info), ["ERROR", "WARN", "INFO"]);
    assert_eq!(shown(Level::Verbose), ["ERROR", "WARN", "INFO", "DEBUG"]);
}

/// Whether a log of `most` with `trace` writes a network access.
fn shows_network(most: Level, trace: Trace) -> bool {
    let kept = capture(most, trace);
    info!(target: NETWORK, event = "net.listening", server.port = 1421_u64);
    !kept.lines().is_empty()
}

/// The listener, each request served, and each model request a run makes is written
/// only with `--network` at a level that shows info (`LOG-network`).
#[test]
fn a_network_access_is_written_only_with_the_network_trace_and_a_level_that_shows_info() {
    assert!(!shows_network(Level::Verbose, Trace::Events));
    assert!(!shows_network(Level::Warn, Trace::WithNetwork));
    assert!(shows_network(Level::Info, Trace::WithNetwork));
    assert!(shows_network(Level::Verbose, Trace::WithNetwork));
}

/// A network access is an `info` line with the target `network` (`LOG-network`).
#[test]
fn a_network_access_is_a_line_with_the_network_target() {
    let kept = capture(Level::Info, Trace::WithNetwork);
    info!(target: NETWORK, event = "net.listening", server.port = 1421_u64);
    let line = kept.last();
    assert_eq!(line["target"], "network");
    assert_eq!(line["server.port"], 1421);
}

/// A line below `verbose` holds none of what a person or a model wrote (`LOG-words`).
#[test]
fn the_words_of_a_person_or_a_model_are_kept_only_by_a_verbose_log() {
    let quiet = capture(Level::Info, Trace::Events);
    assert_eq!(words("secret"), None);
    drop(quiet);
    let _verbose = capture(Level::Verbose, Trace::Events);
    assert_eq!(words("secret"), Some("secret"));
}

/// A field left out is absent from the line (`LOG-words`).
#[test]
fn a_field_left_out_is_absent_from_the_line() {
    let kept = capture(Level::Info, Trace::Events);
    let text = words("secret");
    error!(target: CORE, event = "fault", card = 4_u64, text);
    let line = kept.last();
    assert_eq!(line["card"], 4);
    assert!(line.get("text").is_none(), "{line}");
}

#[test]
fn asking_for_words_inside_an_event_drops_neither_that_event_nor_the_next() {
    let kept = capture(Level::Info, Trace::Events);
    error!(target: CORE, event = "first", text = words("secret"));
    error!(target: CORE, event = "second");
    let events: Vec<Value> = kept
        .read()
        .into_iter()
        .map(|line| line["event"].clone())
        .collect();
    assert_eq!(events, ["first", "second"]);
}

// Writing to more than one place.

/// Each line goes to standard error and to the day's file (`LOG-stream`).
#[test]
fn the_file_gets_the_lines_written_after_it_is_filled_and_standard_error_all_of_them() {
    let out = Kept::default();
    let file = Kept::default();
    let slot = FileSlot::default();
    let to = out.clone();
    let lines = subscriber(Level::Info, Trace::Events, move || to.clone(), slot.clone());
    tracing::subscriber::with_default(lines, || {
        info!(target: CORE, event = "before");
        slot.fill(Box::new(file.clone()));
        info!(target: CORE, event = "after");
    });
    assert_eq!(out.lines().len(), 2);
    let kept = file.lines();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let line: Value = serde_json::from_str(&kept[0]).expect("JSON");
    assert_eq!(line["event"], "after");
}

/// A writer that keeps whether it was flushed.
#[derive(Clone, Default)]
struct Flushed(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Write for Flushed {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

#[test]
fn a_flush_of_the_slot_reaches_the_file_in_it() {
    let file = Flushed::default();
    let slot = FileSlot::default();
    slot.fill(Box::new(file.clone()));
    slot.make_writer().flush().expect("the slot flushes");
    assert!(file.0.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn a_flush_of_an_empty_slot_does_nothing_and_fails_nothing() {
    FileSlot::default()
        .make_writer()
        .flush()
        .expect("an empty slot flushes");
}

#[test]
fn a_file_that_cannot_be_written_does_not_stop_the_lines_on_standard_error() {
    let out = Kept::default();
    let slot = FileSlot::default();
    slot.fill(Box::new(common::Broken));
    let to = out.clone();
    let lines = subscriber(Level::Info, Trace::Events, move || to.clone(), slot);
    tracing::subscriber::with_default(lines, || {
        info!(target: CORE, event = "still written");
    });
    assert_eq!(out.lines().len(), 1);
}

// The files.

/// Today's file in `folder`, by the day in UTC.
fn today(folder: &std::path::Path) -> std::path::PathBuf {
    let now = humantime::format_rfc3339(std::time::SystemTime::now()).to_string();
    let day = &now[..10];
    folder.join(format!("{LOG_PREFIX}.{day}.{LOG_SUFFIX}"))
}

/// The log keeps a file for each day in UTC in the data folder's `logs`, the newest
/// seven (`LOG-stream`).
#[test]
fn the_log_is_a_file_a_day_in_the_logs_folder_and_seven_days_are_kept() {
    assert_eq!(LOG_FOLDER, "logs");
    assert_eq!(LOG_PREFIX, "log");
    assert_eq!(LOG_SUFFIX, "jsonl");
    assert_eq!(DAYS_KEPT, 7);
}

#[test]
fn todays_file_is_named_by_the_day_in_utc_and_holds_whole_lines() {
    let scratch = Scratch::new("log-daily-name");
    let folder = scratch.join(LOG_FOLDER);
    let slot = FileSlot::default();
    slot.fill(Box::new(daily(&folder).expect("the folder and file open")));
    let lines = subscriber(Level::Info, Trace::Events, std::io::sink, slot);
    tracing::subscriber::with_default(lines, || {
        info!(target: CORE, event = "note", text = "one");
        info!(target: CORE, event = "note", text = "two");
    });
    let text = fs::read_to_string(today(&folder)).expect("today's file is there");
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is whole JSON"))
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(lines[1]["text"], "two");
}

#[test]
fn a_second_start_on_the_same_day_adds_to_that_days_file() {
    let scratch = Scratch::new("log-daily-again");
    let folder = scratch.join(LOG_FOLDER);
    ["first start", "second start"]
        .into_iter()
        .for_each(|text| {
            let mut file = daily(&folder).expect("the file opens");
            file.write_all(format!("{text}\n").as_bytes())
                .expect("written");
            file.flush().expect("flushed");
        });
    assert_eq!(
        fs::read_to_string(today(&folder)).expect("read"),
        "first start\nsecond start\n"
    );
    assert_eq!(Scratch::names(&folder).len(), 1);
}

#[test]
fn a_start_keeps_only_the_newest_days_and_the_oldest_files_go() {
    let scratch = Scratch::new("log-daily-kept");
    let folder = scratch.join(LOG_FOLDER);
    // Made as an earlier start made it: open to this account alone.
    thread_flow_system::make_private_folder(&folder).expect("the folder can be made");
    // The newest day's file made first, as files copied or brought back may
    // be, and all in one instant, which a system may not tell apart: the
    // days in the names say which are the newest, not when each was made.
    (1..=9).rev().for_each(|day| {
        fs::write(folder.join(format!("log.2020-01-0{day}.jsonl")), b"old\n").expect("written");
    });
    let mut file = daily(&folder).expect("the file opens");
    file.write_all(b"new\n").expect("written");
    file.flush().expect("flushed");
    let names = Scratch::names(&folder);
    assert_eq!(names.len(), DAYS_KEPT, "{names:?}");
    assert!(
        !names.contains(&String::from("log.2020-01-01.jsonl")),
        "{names:?}"
    );
    assert!(
        names.contains(&String::from("log.2020-01-09.jsonl")),
        "{names:?}"
    );
}

#[test]
fn the_folder_cannot_be_made_where_a_file_has_its_name() {
    let scratch = Scratch::new("log-daily-blocked");
    fs::write(scratch.join(LOG_FOLDER), b"x").expect("written");
    assert!(daily(&scratch.join(LOG_FOLDER)).is_err());
}

/// The `logs` folder is open to the person's account alone (`LOG-folder`)
/// once the log's file is open in it. What the log writes in it is closed
/// to others by the folder, on every system; the file's own rights are the
/// system's (on Unix its mode, on Windows the entry it takes from the
/// folder), and `LOG-folder` says nothing of them.
#[test]
fn the_folder_is_made_open_to_the_persons_account_alone() {
    let scratch = Scratch::new("log-daily-rights");
    let folder = scratch.join(LOG_FOLDER);

    let opened = daily(&folder).map(drop).map_err(|err| err.to_string());

    assert_eq!(
        (opened, thread_flow_system::is_private(&folder).ok()),
        (Ok(()), Some(true))
    );
}

/// `LOG-folder`: a `logs` folder made before and open to the other
/// accounts is made open to the person's account alone, on every system.
#[test]
fn a_folder_open_before_is_made_open_to_the_persons_account_alone() {
    let scratch = Scratch::new("log-daily-rights-before");
    let folder = scratch.join(LOG_FOLDER);
    thread_flow_testkit::place::shared_folder(&folder);
    let before = thread_flow_system::is_private(&folder).ok();

    let opened = daily(&folder).map(drop).map_err(|err| err.to_string());

    assert_eq!(
        (before, opened, thread_flow_system::is_private(&folder).ok()),
        (Some(false), Ok(()), Some(true))
    );
}

/// rig's own events show at `warn` at most, whatever the level (`LOG-rig`).
#[test]
fn rigs_own_events_show_at_warn_at_most_whatever_the_level() {
    use thread_flow_server::log::{RIG_TARGETS, filter};
    let targets = filter(Level::Verbose, Trace::Events);
    RIG_TARGETS.into_iter().for_each(|target| {
        assert!(
            targets.would_enable(target, &tracing::Level::WARN),
            "{target}"
        );
        assert!(
            !targets.would_enable(target, &tracing::Level::INFO),
            "{target}"
        );
    });
    assert!(targets.would_enable("thread_flow_server::run", &tracing::Level::DEBUG));
    let quiet = filter(Level::Error, Trace::Events);
    assert!(!quiet.would_enable("rig_agent::run", &tracing::Level::WARN));
}

// The event table of the core program's spec (`specs/04-server.md`, section 2.6).

/// The event names in `source`: the text between `event = "` and the quote
/// that closes it.
fn events_written(source: &str) -> Vec<String> {
    source
        .match_indices("event = \"")
        .map(|(at, found)| {
            let rest = &source[at + found.len()..];
            rest[..rest.find('"').expect("the name closes")].to_owned()
        })
        .collect()
}

/// The event names in the spec's table of section 2.6, from the first cell
/// of each row.
fn events_specified(spec: &str) -> Vec<String> {
    let from = spec
        .find("### 2.6 The events")
        .expect("the table's section");
    let rest = &spec[from..];
    let to = rest.find("\n## 3.").expect("the section ends");
    rest[..to]
        .lines()
        .filter(|line| line.starts_with('|'))
        .filter_map(|line| line.split('|').nth(1))
        .flat_map(|cell| cell.split('`').skip(1).step_by(2).map(str::to_owned))
        .collect()
}

/// An event's name stays the same text, holds no data, and changes only by a change to
/// the doc, so the table and the code hold each other (`LOG-names`, `LOG-contract`).
#[test]
fn log_events_the_spec_table_holds_every_event_the_program_writes() {
    let spec = include_str!("../../../specs/04-server.md");
    let mut written: Vec<String> = [
        include_str!("../src/run.rs"),
        include_str!("../src/trace.rs"),
        include_str!("../src/actor.rs"),
        include_str!("../src/dump.rs"),
        include_str!("../src/tapes.rs"),
        include_str!("../src/recording.rs"),
    ]
    .into_iter()
    .flat_map(events_written)
    .collect();
    let mut specified = events_specified(spec);
    written.sort();
    written.dedup();
    specified.sort();
    specified.dedup();
    assert_eq!(
        written, specified,
        "the spec's event table and the code differ"
    );
}

/// No line leaves the device: the log names no exporter and no socket, and its sinks are
/// standard error and the day's file in the data folder (`LOG-no-telemetry`).
#[test]
fn log_no_telemetry_the_log_names_no_way_off_the_device() {
    [
        ("log.rs", include_str!("../src/log.rs")),
        ("trace.rs", include_str!("../src/trace.rs")),
    ]
    .into_iter()
    .for_each(|(name, source)| {
        [
            "opentelemetry",
            "otlp",
            "exporter",
            "TcpStream",
            "UdpSocket",
        ]
        .into_iter()
        .for_each(|word| {
            assert!(!source.contains(word), "{name} names {word}");
        });
    });
}
