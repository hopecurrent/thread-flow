// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Conformance: whether a run's events follow the process model, rather than
//! only whether each event has the fields it should. The model is the same
//! one a runtime check would use; the check reads the log after the run.

mod common;

use common::{started, tracer};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use thread_flow_ports::ModelHost;
use thread_flow_ports::host::{Ending, FromHost, Outcome, Question, ToHost};
use thread_flow_server::log::Level;
use thread_flow_service::core::Event;

/// What the check knows about one run.
struct Stage {
    running: bool,
    asked: HashSet<u64>,
    scripts: HashSet<u64>,
}

fn trace_of(line: &Value) -> Result<String, String> {
    line["trace"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| String::from("an event that needs a run has no trace"))
}

fn id_of(line: &Value) -> Result<u64, String> {
    line["id"]
        .as_u64()
        .ok_or_else(|| String::from("an event that needs an id has none"))
}

fn running<'a>(
    line: &Value,
    runs: &'a mut HashMap<String, Stage>,
) -> Result<&'a mut Stage, String> {
    let trace = trace_of(line)?;
    let stage = runs
        .get_mut(&trace)
        .ok_or_else(|| format!("{trace} has no started run"))?;
    if !stage.running {
        return Err(format!("{trace} settled before this event"));
    }
    Ok(stage)
}

/// The model of one run: it starts once, it settles once, a question is asked
/// before it is answered, a script starts before it ends, and no event for the
/// run comes after it settles.
fn check(lines: &[Value]) -> Result<(), String> {
    let mut runs: HashMap<String, Stage> = HashMap::new();
    lines
        .iter()
        .try_for_each(|line| check_line(&mut runs, line))
}

/// Checks one line against the runs seen so far.
fn check_line(runs: &mut HashMap<String, Stage>, line: &Value) -> Result<(), String> {
    match line["event"].as_str().unwrap_or_default() {
        "run.started" => {
            let trace = trace_of(line)?;
            if runs.contains_key(&trace) {
                return Err(format!("{trace} started twice"));
            }
            runs.insert(
                trace,
                Stage {
                    running: true,
                    asked: HashSet::new(),
                    scripts: HashSet::new(),
                },
            );
        }
        "run.settled" => {
            let trace = trace_of(line)?;
            let stage = runs
                .get_mut(&trace)
                .ok_or_else(|| format!("{trace} settled without a start"))?;
            if !stage.running {
                return Err(format!("{trace} settled twice"));
            }
            stage.running = false;
        }
        "question.asked" => {
            let id = id_of(line)?;
            running(line, runs)?.asked.insert(id);
        }
        "question.answered" => {
            let id = id_of(line)?;
            if !running(line, runs)?.asked.remove(&id) {
                return Err(format!("question {id} answered without being asked"));
            }
        }
        "script.started" => {
            let id = id_of(line)?;
            running(line, runs)?.scripts.insert(id);
        }
        "script.ended" => {
            let id = id_of(line)?;
            if !running(line, runs)?.scripts.remove(&id) {
                return Err(format!("script {id} ended without starting"));
            }
        }
        "source.landed" | "source.discarded" => {
            running(line, runs)?;
        }
        _ => {}
    }
    Ok(())
}

fn settle(run: &str) -> Event {
    Event::Host(FromHost::Settled {
        run: run.to_owned(),
        ending: Ending::Stopped,
        spent_ms: 0,
    })
}

fn ask(id: u64, run: &str) -> Event {
    Event::Host(FromHost::Ask {
        id,
        run: run.to_owned(),
        question: Question::Access {
            path: String::from("/work/a"),
        },
    })
}

#[test]
fn a_run_that_starts_and_settles_conforms() {
    let (_host, tracer, kept, _trace) = started(Level::Info);
    let _handled = tracer.taken(&settle("card-3"));
    assert_eq!(check(&kept.read()), Ok(()));
}

#[test]
fn a_settle_without_a_start_is_a_violation() {
    let (tracer, kept) = tracer(Level::Info);
    let _handled = tracer.taken(&settle("card-3"));
    let failure = check(&kept.read()).expect_err("a settle without a start");
    assert!(!failure.is_empty(), "{failure}");
}

#[test]
fn a_second_settle_is_a_violation() {
    let (_host, tracer, kept, _trace) = started(Level::Info);
    let _handled = tracer.taken(&settle("card-3"));
    let _handled = tracer.taken(&settle("card-3"));
    let failure = check(&kept.read()).expect_err("a second settle");
    assert!(!failure.is_empty(), "{failure}");
}

#[test]
fn a_question_after_the_run_settles_is_a_violation() {
    let (_host, tracer, kept, _trace) = started(Level::Verbose);
    let _handled = tracer.taken(&settle("card-3"));
    let _handled = tracer.taken(&ask(7, "card-3"));
    let failure = check(&kept.read()).expect_err("a question after the settle");
    assert!(!failure.is_empty(), "{failure}");
}

#[test]
fn an_answer_without_a_question_is_a_violation() {
    let (mut host, _tracer, kept, _trace) = started(Level::Verbose);
    host.send(&ToHost::Reply {
        id: 7,
        outcome: Outcome::Done,
    })
    .expect("the host takes the reply");
    let failure = check(&kept.read()).expect_err("an answer without a question");
    assert!(!failure.is_empty(), "{failure}");
}
