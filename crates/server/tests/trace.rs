// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The trace (`src/trace.rs`): the lines for what goes into the core and
//! for what the core does through its ports, the trace id of a run, and
//! the cause of a line.

mod common;

use common::{Captured, capture, run_record, started, tracer};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use thread_flow_ports::host::{Ending, FromHost, HostError, Outcome, Question, ToHost};
use thread_flow_ports::{ModelHost, Runner, Source};
use thread_flow_protocol::{Action, Decision, DoerChoice, Fault, Intent, Part, ViewRef};
use thread_flow_server::inner::network::Sent;
use thread_flow_server::log::{Level, Trace};
use thread_flow_server::trace::{
    NAME_BYTES, TIMED_MOST, TracedHost, TracedRunner, TracedSource, Tracer,
};
use thread_flow_service::core::Event;
use thread_flow_service::fakes::{FakeRunner, FakeSource, RecordingHost};

/// Every line the log wrote.
fn read(kept: &Captured) -> Vec<Value> {
    kept.read()
}

/// The last line the log wrote.
fn last(kept: &Captured) -> Value {
    kept.last()
}

fn ask(id: u64, question: Question) -> Event {
    Event::Host(FromHost::Ask {
        id,
        run: String::from("card-3"),
        question,
    })
}

// An intent.

#[test]
fn an_intent_is_a_line_with_its_kind_and_its_card_and_never_its_text() {
    let (tracer, kept) = tracer(Level::Verbose);
    let _handled = tracer.taken(&Event::Intent(Intent::Report {
        card: 4,
        result: String::from("THE PERSON'S WORDS"),
    }));
    let line = last(&kept);
    assert_eq!(line["event"], "intent.taken");
    assert_eq!(line["level"], "INFO");
    assert_eq!(line["target"], "core");
    assert_eq!(line["kind"], "report");
    assert_eq!(line["card"], 4);
    assert!(!kept.lines().concat().contains("WORDS"));
}

#[test]
fn a_new_card_is_a_line_with_its_doer_and_no_card_and_never_its_text() {
    let (tracer, kept) = tracer(Level::Verbose);
    let _handled = tracer.taken(&Event::Intent(Intent::NewCard {
        what: String::from("THE PERSON'S WORDS"),
        doer: DoerChoice::Character,
        waits_on: vec![1],
        request: String::from("KEY"),
    }));
    let line = last(&kept);
    assert_eq!(line["kind"], "new-card");
    assert_eq!(line["doer"], "character");
    assert_eq!(line["card"], Value::Null);
    let all = kept.lines().concat();
    assert!(!all.contains("WORDS") && !all.contains("KEY"), "{all}");
}

#[test]
fn a_move_and_a_decision_name_their_word() {
    let (tracer, kept) = tracer(Level::Info);
    let _handled = tracer.taken(&Event::Intent(Intent::Move {
        card: 2,
        action: Action::Accept,
    }));
    assert_eq!(last(&kept)["action"], "accept");
    let _handled = tracer.taken(&Event::Intent(Intent::Decide {
        card: 2,
        ask: String::from("7"),
        decision: Decision::Refuse,
    }));
    assert_eq!(last(&kept)["decision"], "refuse");
}

#[test]
fn the_program_writes_its_trace_only_through_wrote() {
    [
        ("run.rs", include_str!("../src/run.rs")),
        ("trace.rs", include_str!("../src/trace.rs")),
    ]
    .into_iter()
    .for_each(|(name, source)| {
        ["info", "debug", "warn", "error"]
            .into_iter()
            .for_each(|level| {
                let plain = format!("tracing::{level}!");
                assert!(!source.contains(&plain), "{name} writes {plain}");
            });
    });
}

#[test]
fn a_line_names_the_code_that_wrote_it() {
    let (tracer, kept) = tracer(Level::Info);
    let _handled = tracer.taken(&Event::Intent(Intent::Move {
        card: 2,
        action: Action::Accept,
    }));
    let line = last(&kept);
    let file = line["file"].as_str().expect("a line names its file");
    // The file as the compiler names it, with this system's separator.
    assert!(
        std::path::Path::new(file).ends_with(std::path::Path::new("src").join("trace.rs")),
        "{file}"
    );
    assert!(line["line"].is_u64(), "{line}");
}

#[test]
fn showing_a_screen_is_a_verbose_line_with_the_view_and_its_card() {
    let show = Event::Intent(Intent::Show {
        view: ViewRef::Card { number: 9 },
    });
    let (quiet, kept) = tracer(Level::Info);
    let _handled = quiet.taken(&show);
    assert!(kept.lines().is_empty());
    let (tracer, kept) = tracer(Level::Verbose);
    let _handled = tracer.taken(&show);
    let line = last(&kept);
    assert_eq!(line["level"], "DEBUG");
    assert_eq!(line["view"], "card");
    assert_eq!(line["card"], 9);
}

// A run.

/// A run's trace id is 32 hex characters, written as `trace` on every line until the
/// run settles (`LOG-trace`).
#[test]
fn a_run_that_starts_is_a_line_with_a_new_trace_its_card_and_its_model() {
    let (_host, _tracer, kept, trace) = started(Level::Info);
    let line = last(&kept);
    assert_eq!(line["event"], "run.started");
    assert_eq!(line["level"], "INFO");
    assert_eq!(line["card"], 3);
    assert_eq!(line["model"], "openrouter/some/model");
    assert_eq!(line["tools"], 2);
    assert_eq!(line["entries"], 1);
    assert_eq!(trace.len(), 32, "{trace}");
    assert!(
        trace.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{trace}"
    );
    let all = kept.lines().concat();
    assert!(!all.contains("WORDS") && !all.contains("PROMPT"), "{all}");
}

#[test]
fn two_runs_have_two_traces() {
    let (mut host, _tracer, kept, first) = started(Level::Info);
    host.send(&run_record("card-4"))
        .expect("the host takes the run");
    let second = last(&kept)["trace"].clone();
    assert_ne!(second, json!(first));
    assert_eq!(last(&kept)["card"], 4);
}

#[test]
fn a_run_the_host_did_not_take_is_a_warning_with_why_and_no_trace() {
    let (tracer, kept) = tracer(Level::Info);
    let down = RecordingHost::new();
    down.go_down();
    let mut host = TracedHost::new(Box::new(down), tracer);
    assert!(host.send(&run_record("card-3")).is_err());
    let line = last(&kept);
    assert_eq!(line["event"], "run.started");
    assert_eq!(line["level"], "WARN");
    assert_eq!(line["failed"], "broken pipe");
    assert_eq!(line["trace"], Value::Null);
}

#[test]
fn a_trace_and_the_effect_it_names_are_asserted_together() {
    let (tracer, kept) = tracer(Level::Info);
    let inner = RecordingHost::new();
    let mut host = TracedHost::new(Box::new(inner.clone()), tracer);
    host.send(&run_record("card-3"))
        .expect("the host takes the run");
    assert_eq!(last(&kept)["event"], "run.started");
    assert_eq!(inner.records(), vec![run_record("card-3")]);
}

#[test]
fn a_run_that_settles_is_a_line_with_its_trace_its_ending_and_its_times() {
    let (_host, tracer, kept, trace) = started(Level::Info);
    let _handled = tracer.taken(&Event::Host(FromHost::Settled {
        run: String::from("card-3"),
        ending: Ending::Failed {
            text: String::from("THE MODEL'S WORDS"),
        },
        spent_ms: 1200,
    }));
    let line = last(&kept);
    assert_eq!(line["event"], "run.settled");
    assert_eq!(line["level"], "INFO");
    assert_eq!(line["trace"], json!(trace));
    assert_eq!(line["card"], 3);
    assert_eq!(line["ending"], "failed");
    assert_eq!(line["spent_ms"], 1200);
    assert!(line["ms"].is_u64(), "{line}");
    assert!(!kept.lines().concat().contains("WORDS"));
}

#[test]
fn a_settled_run_has_no_trace_any_more() {
    let (_host, tracer, kept, _trace) = started(Level::Verbose);
    let settled = Event::Host(FromHost::Settled {
        run: String::from("card-3"),
        ending: Ending::Stopped,
        spent_ms: 0,
    });
    let _handled = tracer.taken(&settled);
    let _handled = tracer.taken(&settled);
    let line = last(&kept);
    assert_eq!(line["trace"], Value::Null);
    assert_eq!(line["ms"], Value::Null);
}

#[test]
fn a_stop_sent_to_the_host_is_a_line_with_the_runs_trace() {
    let (mut host, _tracer, kept, trace) = started(Level::Info);
    host.send(&ToHost::Stop {
        run: String::from("card-3"),
    })
    .expect("the host takes the stop");
    let line = last(&kept);
    assert_eq!(line["event"], "run.stop.sent");
    assert_eq!(line["trace"], json!(trace));
}

// The host's records and its questions.

#[test]
fn a_host_that_is_ready_is_a_line_with_its_versions() {
    let (tracer, kept) = tracer(Level::Info);
    let _handled = tracer.taken(&Event::Host(FromHost::Ready {
        versions: String::from("rig-agent 0.47.0"),
    }));
    let line = last(&kept);
    assert_eq!(line["event"], "host.ready");
    assert_eq!(line["target"], "host");
    assert_eq!(line["protocol"], Value::Null);
    assert_eq!(line["versions"], "rig-agent 0.47.0");
}

#[test]
fn a_ready_host_ends_every_trace() {
    let (_host, tracer, kept, _trace) = started(Level::Verbose);
    let _handled = tracer.taken(&Event::Host(FromHost::Ready {
        versions: String::new(),
    }));
    let _handled = tracer.taken(&ask(
        1,
        Question::RunScript {
            name: String::from("test"),
        },
    ));
    assert_eq!(last(&kept)["trace"], Value::Null);
}

#[test]
fn a_long_name_from_the_host_is_cut() {
    let (tracer, kept) = tracer(Level::Info);
    let _handled = tracer.taken(&Event::Host(FromHost::Ready {
        versions: "é".repeat(NAME_BYTES),
    }));
    let versions = last(&kept)["versions"].as_str().map(str::len);
    assert_eq!(versions, Some(NAME_BYTES));
}

#[test]
fn an_entry_is_a_verbose_line_with_its_kind_and_never_the_entry() {
    let (_host, tracer, kept, trace) = started(Level::Verbose);
    let _handled = tracer.taken(&Event::Host(FromHost::Entry {
        run: String::from("card-3"),
        entry: json!({ "text": "THE MODEL'S WORDS" }),
    }));
    let line = last(&kept);
    assert_eq!(line["event"], "host.record");
    assert_eq!(line["level"], "DEBUG");
    assert_eq!(line["kind"], "entry");
    assert_eq!(line["trace"], json!(trace));
    assert!(!kept.lines().concat().contains("WORDS"));
}

#[test]
fn a_fault_record_is_a_verbose_line_with_its_kind_with_or_without_a_run() {
    let (_host, tracer, kept, trace) = started(Level::Verbose);
    [
        (Some(String::from("card-3")), json!(trace)),
        (None, Value::Null),
    ]
    .into_iter()
    .for_each(|(run, wanted)| {
        let _handled = tracer.taken(&Event::Host(FromHost::Fault {
            run,
            text: String::from("WORDS"),
        }));
        let line = last(&kept);
        assert_eq!(line["event"], "host.record");
        assert_eq!(line["kind"], "fault");
        assert_eq!(line["trace"], wanted);
    });
    assert!(!kept.lines().concat().contains("WORDS"));
}

#[test]
fn a_question_and_its_answer_are_verbose_lines_by_kind_with_the_time_between() {
    let (mut host, tracer, kept, trace) = started(Level::Verbose);
    let _handled = tracer.taken(&ask(
        7,
        Question::WriteFile {
            path: String::from("/work/SECRET-PATH"),
            content: String::from("THE MODEL'S WORDS"),
        },
    ));
    let asked = last(&kept);
    assert_eq!(asked["event"], "question.asked");
    assert_eq!(asked["level"], "DEBUG");
    assert_eq!(asked["kind"], "write-file");
    assert_eq!(asked["id"], 7);
    assert_eq!(asked["trace"], json!(trace));
    host.send(&ToHost::Reply {
        id: 7,
        outcome: Outcome::Failed {
            error: HostError::Outside,
            text: String::from("/work/SECRET-PATH"),
        },
    })
    .expect("the host takes the reply");
    let answered = last(&kept);
    assert_eq!(answered["event"], "question.answered");
    assert_eq!(answered["level"], "DEBUG");
    assert_eq!(answered["kind"], "write-file");
    assert_eq!(answered["outcome"], "failed");
    assert_eq!(answered["error"], "outside");
    assert_eq!(answered["trace"], json!(trace));
    assert_eq!(answered["card"], 3);
    assert!(answered["ms"].is_u64(), "{answered}");
    let all = kept.lines().concat();
    assert!(!all.contains("WORDS") && !all.contains("SECRET"), "{all}");
}

#[test]
fn an_answer_to_a_question_nobody_asked_names_no_kind_and_no_time() {
    let (mut host, _tracer, kept, _trace) = started(Level::Verbose);
    host.send(&ToHost::Reply {
        id: 99,
        outcome: Outcome::Allowed,
    })
    .expect("the host takes the reply");
    let line = last(&kept);
    assert_eq!(line["outcome"], "allowed");
    assert_eq!(line["kind"], Value::Null);
    assert_eq!(line["ms"], Value::Null);
    assert_eq!(line["error"], Value::Null);
}

#[test]
fn the_trace_times_at_most_its_bound_of_questions_and_the_next_has_no_kind_at_its_answer() {
    let (mut host, tracer, kept, _trace) = started(Level::Verbose);
    // The same question, asked once for each id up to the bound and one past it.
    (0..=TIMED_MOST as u64).for_each(|id| {
        let _handled = tracer.taken(&ask(
            id,
            Question::Access {
                path: String::from("/work/a"),
            },
        ));
    });
    let answer = |id| ToHost::Reply {
        id,
        outcome: Outcome::Done,
    };
    host.send(&answer(TIMED_MOST as u64 - 1))
        .expect("the host takes the reply");
    assert_eq!(last(&kept)["kind"], "access");
    host.send(&answer(TIMED_MOST as u64))
        .expect("the host takes the reply");
    assert_eq!(last(&kept)["kind"], Value::Null);
}

#[test]
fn a_question_is_answered_once() {
    let (mut host, tracer, kept, _trace) = started(Level::Verbose);
    let _handled = tracer.taken(&ask(
        7,
        Question::Access {
            path: String::from("/work/a"),
        },
    ));
    let reply = ToHost::Reply {
        id: 7,
        outcome: Outcome::Done,
    };
    host.send(&reply).expect("the host takes the reply");
    assert_eq!(last(&kept)["kind"], "access");
    host.send(&reply).expect("the host takes the reply");
    assert_eq!(last(&kept)["kind"], Value::Null);
}

#[test]
fn a_run_that_settles_takes_its_waiting_questions_with_it() {
    let (mut host, tracer, kept, _trace) = started(Level::Verbose);
    let _handled = tracer.taken(&ask(
        7,
        Question::Access {
            path: String::from("/work/a"),
        },
    ));
    let _handled = tracer.taken(&Event::Host(FromHost::Settled {
        run: String::from("card-3"),
        ending: Ending::Stopped,
        spent_ms: 0,
    }));
    host.send(&ToHost::Reply {
        id: 7,
        outcome: Outcome::Done,
    })
    .expect("the host takes the reply");
    assert_eq!(last(&kept)["kind"], Value::Null);
}

#[test]
fn an_alarm_that_goes_off_is_traced_on_its_run_at_verbose() {
    let (_host, tracer, kept, trace) = started(Level::Verbose);
    let _handled = tracer.taken(&Event::Due { card: 3 });
    let line = last(&kept);
    assert_eq!(line["event"], "alarm.taken");
    assert_eq!(line["level"], "DEBUG");
    assert_eq!(line["card"], 3);
    assert_eq!(line["trace"], json!(trace));
}

/// `WEAVE-ask-again`, `LOG-events`: a read of a waiting card's record is a
/// verbose line with its card and what it showed by its fixed word, and
/// never a weave's own words.
#[test]
fn a_read_of_a_waiting_record_is_a_verbose_line_with_its_card_and_never_the_states_name() {
    let (tracer, kept) = tracer(Level::Verbose);
    let _handled = tracer.taken(&Event::Record(thread_flow_service::weaves::RecordRead {
        card: 3,
        weave: String::from("mill"),
        record: String::from("r1"),
        seen: thread_flow_service::weaves::Seen::Moving {
            state: String::from("larch"),
            why: Some(String::from("It dries.")),
        },
    }));
    let line = last(&kept);
    assert_eq!(line["event"], "weave.read");
    assert_eq!(line["level"], "DEBUG");
    assert_eq!(line["card"], 3);
    assert_eq!(line["seen"], "moving");
    assert!(!line.to_string().contains("larch"), "{line}");
}

// The spans.

/// The names of a line's spans, outermost first.
fn spans(line: &Value) -> Vec<Value> {
    line["spans"].as_array().cloned().unwrap_or_default()
}

/// A line written while the service handles an event holds the span it happened in and
/// every span around it (`LOG-spans`).
#[test]
fn a_line_written_while_an_event_is_handled_is_inside_that_events_span() {
    let (tracer, kept) = tracer(Level::Info);
    let mut host = TracedHost::new(Box::new(RecordingHost::new()), tracer.clone());
    let handled = tracer.taken(&Event::Intent(Intent::Move {
        card: 3,
        action: Action::Promise,
    }));
    let inside = handled.enter();
    host.send(&run_record("card-3"))
        .expect("the host takes the run");
    assert_eq!(
        spans(&last(&kept)),
        [json!({ "name": "handle", "kind": "move" })]
    );
    drop(inside);
    host.send(&run_record("card-4"))
        .expect("the host takes the run");
    assert_eq!(last(&kept)["spans"], Value::Null);
}

#[test]
fn the_line_of_an_event_on_its_way_in_is_inside_its_own_span() {
    let (tracer, kept) = tracer(Level::Info);
    let _handled = tracer.taken(&Event::Intent(Intent::Move {
        card: 3,
        action: Action::Promise,
    }));
    assert_eq!(
        spans(&last(&kept)),
        [json!({ "name": "handle", "kind": "move" })]
    );
}

/// An event of a run is handled inside the `run` span, with the card and the trace id
/// (`LOG-spans`).
#[test]
fn an_event_of_a_run_is_handled_inside_the_runs_span_and_not_inside_the_one_that_started_it() {
    let (mut host, tracer, kept, trace) = started(Level::Verbose);
    let handled = tracer.taken(&ask(
        7,
        Question::Access {
            path: String::from("/work/a"),
        },
    ));
    let _inside = handled.enter();
    host.send(&ToHost::Reply {
        id: 7,
        outcome: Outcome::Done,
    })
    .expect("the host takes the reply");
    assert_eq!(
        spans(&last(&kept)),
        [
            json!({ "name": "run", "card": 3, "trace": trace }),
            json!({ "name": "handle", "kind": "ask" }),
        ]
    );
}

#[test]
fn an_event_of_a_run_that_has_settled_is_handled_in_a_span_of_its_own() {
    let (_host, tracer, kept, _trace) = started(Level::Verbose);
    let _settled = tracer.taken(&Event::Host(FromHost::Settled {
        run: String::from("card-3"),
        ending: Ending::Stopped,
        spent_ms: 0,
    }));
    let _handled = tracer.taken(&ask(
        8,
        Question::Access {
            path: String::from("/work/a"),
        },
    ));
    assert_eq!(
        spans(&last(&kept)),
        [json!({ "name": "handle", "kind": "ask" })]
    );
}

// A fault.

fn fault(card: Option<u64>) -> Fault {
    Fault {
        at: String::from("2026-11-22T10:00:00Z"),
        part: Part::Host,
        card,
        text: String::from("Connection error."),
    }
}

#[test]
fn a_fault_is_an_error_with_its_part_its_card_and_its_runs_trace() {
    let (_host, tracer, kept, trace) = started(Level::Info);
    tracer.fault(&fault(Some(3)));
    let line = last(&kept);
    assert_eq!(line["event"], "fault");
    assert_eq!(line["level"], "ERROR");
    assert_eq!(line["in"], "host");
    assert_eq!(line["card"], 3);
    assert_eq!(line["trace"], json!(trace));
    assert_eq!(line["text"], Value::Null);
}

#[test]
fn a_fault_with_no_card_names_none_and_a_verbose_log_holds_its_words() {
    let (tracer, kept) = tracer(Level::Verbose);
    tracer.fault(&fault(None));
    let line = last(&kept);
    assert_eq!(line["card"], Value::Null);
    assert_eq!(line["text"], "Connection error.");
}

// A request a run's model made.

fn network(error: Option<&str>) -> Sent {
    Sent {
        method: String::from("POST"),
        host: String::from("openrouter.ai"),
        port: 443,
        path: String::from("/api/v1/chat/completions"),
        status: error.is_none().then_some(200),
        ms: 1500,
        error: error.map(str::to_owned),
    }
}

#[test]
fn a_models_request_is_a_network_line_with_the_standard_names_and_the_runs_trace() {
    let (_host, tracer, kept, trace) = started(Level::Info);
    tracer.sent("card-3", &network(None));
    let line = last(&kept);
    assert_eq!(line["event"], "net.request.sent");
    assert_eq!(line["target"], "network");
    assert_eq!(line["http.request.method"], "POST");
    assert_eq!(line["server.address"], "openrouter.ai");
    assert_eq!(line["server.port"], 443);
    assert_eq!(line["url.path"], "/api/v1/chat/completions");
    assert_eq!(line["http.response.status_code"], 200);
    assert_eq!(line["error.type"], Value::Null);
    assert_eq!(line["ms"], 1500);
    assert_eq!(line["card"], 3);
    assert_eq!(line["trace"], json!(trace));
}

#[test]
fn a_models_request_that_failed_names_its_error_and_no_status() {
    let (tracer, kept) = tracer(Level::Info);
    tracer.sent("", &network(Some("transient")));
    let line = last(&kept);
    assert_eq!(line["error.type"], "transient");
    assert_eq!(line["http.response.status_code"], Value::Null);
    assert_eq!(line["card"], Value::Null);
    assert_eq!(line["trace"], Value::Null);
}

#[test]
fn a_models_request_is_not_written_by_a_log_that_was_not_told_to() {
    let kept = capture(Level::Verbose, Trace::Events);
    let tracer = Tracer::new();
    tracer.sent("card-3", &network(None));
    assert!(kept.lines().is_empty(), "{:?}", kept.lines());
}

// The source.

fn source(most: Level) -> (TracedSource<FakeSource>, FakeSource, Captured) {
    let (tracer, kept) = tracer(most);
    let inner = FakeSource::new(PathBuf::from("/work"));
    (
        TracedSource::new(Box::new(inner.clone()), tracer),
        inner,
        kept,
    )
}

#[test]
fn a_scratch_area_that_opens_is_a_verbose_line() {
    let (mut source, _inner, kept) = source(Level::Verbose);
    source.open(5).expect("the source opens");
    let line = last(&kept);
    assert_eq!(line["event"], "source.opened");
    assert_eq!(line["level"], "DEBUG");
    assert_eq!(line["target"], "source");
    assert_eq!(line["card"], 5);
}

#[test]
fn a_landing_is_a_line_with_how_it_ended() {
    let (mut source, inner, kept) = source(Level::Info);
    source.open(5).expect("the source opens");
    source
        .land(5, "THE PERSON'S WORDS")
        .expect("the source lands");
    let line = last(&kept);
    assert_eq!(line["event"], "source.landed");
    assert_eq!(line["level"], "INFO");
    assert_eq!(line["card"], 5);
    assert_eq!(line["ending"], "nothing");
    source.open(6).expect("the source opens");
    source
        .write_place(6, Path::new("a.txt"))
        .expect("the source gives a place");
    inner.held().lock().expect("the lock").conflict = vec![PathBuf::from("a.txt")];
    source.land(6, "work").expect("a conflict is no error");
    let line = last(&kept);
    assert_eq!(line["ending"], "conflict");
    assert_eq!(line["conflicts"], 1);
    assert!(!kept.lines().concat().contains("WORDS"));
}

#[test]
fn a_change_that_lands_says_landed() {
    let (mut source, _inner, kept) = source(Level::Info);
    source.open(6).expect("the source opens");
    source
        .write_place(6, Path::new("a.txt"))
        .expect("the source gives a place");
    source.land(6, "work").expect("the source lands");
    assert_eq!(last(&kept)["ending"], "landed");
}

#[test]
fn a_discard_is_a_line() {
    let (mut source, _inner, kept) = source(Level::Info);
    source.open(5).expect("the source opens");
    source.discard(5).expect("the source discards");
    let line = last(&kept);
    assert_eq!(line["event"], "source.discarded");
    assert_eq!(line["card"], 5);
}

#[test]
fn a_source_that_refuses_is_a_warning_with_the_kind_and_the_words_only_when_verbose() {
    [
        (Level::Info, Value::Null),
        (Level::Verbose, json!("refused")),
    ]
    .into_iter()
    .for_each(|(most, text)| {
        let (mut source, inner, kept) = source(most);
        inner.held().lock().expect("the lock").broken = true;
        assert!(source.open(5).is_err());
        assert!(source.land(5, "work").is_err());
        assert!(source.discard(5).is_err());
        let lines = read(&kept);
        let events: Vec<&Value> = lines.iter().map(|line| &line["event"]).collect();
        assert_eq!(
            events,
            ["source.opened", "source.landed", "source.discarded"]
        );
        lines.iter().for_each(|line| {
            assert_eq!(line["level"], "WARN");
            assert_eq!(line["failed"], "permission denied");
            assert_eq!(line["text"], text);
        });
    });
}

#[test]
fn the_traced_source_answers_as_the_source_does() {
    let (mut traced, inner, _kept) = source(Level::Info);
    traced.open(5).expect("the source opens");
    let rel = Path::new("a.txt");
    assert_eq!(
        traced.write_place(5, rel).ok(),
        Some(FakeSource::scratch(5).join("a.txt"))
    );
    assert_eq!(
        traced.read_place(5, rel).ok(),
        inner.read_place(5, rel).ok()
    );
    assert_eq!(traced.changed(5).ok(), Some(vec![PathBuf::from("a.txt")]));
    assert_eq!(traced.workdir(5), inner.workdir(5));
    assert_eq!(
        traced.list(5, Path::new("")).ok(),
        inner.list(5, Path::new("")).ok()
    );
    assert_eq!(
        traced.files(5, Path::new("")).ok(),
        inner.files(5, Path::new("")).ok()
    );
    assert_eq!(
        inner
            .held()
            .lock()
            .expect("the lock")
            .calls
            .first()
            .map(String::as_str),
        Some("open 5")
    );
}

// The runner.

#[test]
fn a_script_that_starts_and_ends_is_two_lines_with_its_exit_status_and_its_time() {
    let (_host, tracer, kept, trace) = started(Level::Info);
    let inner = FakeRunner::new();
    let mut runner = TracedRunner::new(Box::new(inner.clone()), tracer.clone());
    let words = [String::from("THE-PERSONS-COMMAND")];
    runner
        .start(3, 8, Path::new("/scratch/3"), &words)
        .expect("the runner starts");
    assert_eq!(inner.started().len(), 1);
    let line = last(&kept);
    assert_eq!(line["event"], "script.started");
    assert_eq!(line["level"], "INFO");
    assert_eq!(line["target"], "runner");
    assert_eq!(line["card"], 3);
    assert_eq!(line["id"], 8);
    assert_eq!(line["trace"], json!(trace));
    let _handled = tracer.taken(&Event::Ran {
        card: 3,
        id: 8,
        outcome: Outcome::Ran {
            code: Some(2),
            output: String::from("THE SCRIPT'S WORDS"),
        },
    });
    let line = last(&kept);
    assert_eq!(line["event"], "script.ended");
    assert_eq!(line["ending"], "ran");
    assert_eq!(line["code"], 2);
    assert_eq!(line["trace"], json!(trace));
    assert!(line["ms"].is_u64(), "{line}");
    let all = kept.lines().concat();
    assert!(!all.contains("WORDS") && !all.contains("COMMAND"), "{all}");
}

#[test]
fn the_trace_times_at_most_its_bound_of_scripts_and_the_next_ends_with_no_time() {
    let (_host, tracer, kept, _trace) = started(Level::Info);
    let mut runner = TracedRunner::new(Box::new(FakeRunner::new()), tracer.clone());
    // The same script, started once for each id up to the bound and one past it.
    (0..=TIMED_MOST as u64).for_each(|id| {
        runner
            .start(3, id, Path::new("/scratch/3"), &[])
            .expect("the runner starts");
    });
    let ended = |id| Event::Ran {
        card: 3,
        id,
        outcome: Outcome::Ran {
            code: Some(0),
            output: String::new(),
        },
    };
    let _handled = tracer.taken(&ended(TIMED_MOST as u64 - 1));
    assert!(last(&kept)["ms"].is_u64(), "{}", last(&kept));
    let _handled = tracer.taken(&ended(TIMED_MOST as u64));
    assert_eq!(last(&kept)["ms"], Value::Null);
}

#[test]
fn a_scripts_words_are_in_a_verbose_log() {
    let (tracer, kept) = tracer(Level::Verbose);
    let mut runner = TracedRunner::new(Box::new(FakeRunner::new()), tracer);
    let words = [String::from("cargo"), String::from("test")];
    runner
        .start(3, 8, Path::new("/scratch/3"), &words)
        .expect("the runner starts");
    assert_eq!(last(&kept)["words"], "cargo test");
}

#[test]
fn a_script_that_cannot_start_is_a_warning_and_is_not_timed() {
    let (tracer, kept) = tracer(Level::Info);
    let inner = FakeRunner::new();
    inner.refuse();
    let mut runner = TracedRunner::new(Box::new(inner), tracer.clone());
    assert!(runner.start(3, 8, Path::new("/scratch/3"), &[]).is_err());
    let line = last(&kept);
    assert_eq!(line["level"], "WARN");
    assert_eq!(line["failed"], "permission denied");
    let _handled = tracer.taken(&Event::Ran {
        card: 3,
        id: 8,
        outcome: Outcome::Failed {
            error: HostError::Device,
            text: String::from("refused"),
        },
    });
    let line = last(&kept);
    assert_eq!(line["ending"], "failed");
    assert_eq!(line["code"], Value::Null);
    assert_eq!(line["ms"], Value::Null);
}

#[test]
fn a_script_stopped_by_a_signal_has_no_exit_status() {
    let (tracer, kept) = tracer(Level::Info);
    let _handled = tracer.taken(&Event::Ran {
        card: 3,
        id: 8,
        outcome: Outcome::Ran {
            code: None,
            output: String::new(),
        },
    });
    let line = last(&kept);
    assert_eq!(line["ending"], "ran");
    assert_eq!(line["code"], Value::Null);
}
