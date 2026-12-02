// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Every combination of the options that changes how the program runs,
//! as tables (Meszaros, *xUnit Test Patterns*, "Data-Driven Test"). Each row
//! holds a command line and what the program must make of it; the test
//! reads the row, hands the command line to the program's own code, and
//! compares. The test computes no expected value itself, so it holds no
//! logic that could break (Meszaros, "Conditional Test Logic";
//! *Software Engineering at Google*, ch. 12, "Don't Put Logic in Tests").
//!
//! `plan.csv`: the options that choose a path, `--sandbox`, `--network`,
//! `--model`, `--log`, and a token from the shell, in all 120 combinations,
//! each row's options in its own order.
//! The words are those the program writes in its `program.started` line.
//!
//! `levels.csv`: one run's events, at each level, with and without
//! `--network`, and the events the log writes, in the order written.

mod common;

use common::Kept;
use serde_json::Value;
use thread_flow_ports::host::{FromHost, Question};
use thread_flow_protocol::{Fault, FaultKind, Part};
use thread_flow_server::args::{Asked, Options, read};
use thread_flow_server::inner::network::Sent;
use thread_flow_server::log::FileSlot;
use thread_flow_server::run::{plan, subscriber_of};
use thread_flow_server::trace::{Tracer, model_name};
use thread_flow_service::core::Event;

const PLANS: &str = include_str!("plan.csv");
const LEVELS: &str = include_str!("levels.csv");

/// The options of one row's command line, with `token` as the shell's.
fn options_of(command_line: &str, token: &str) -> Options {
    let mut line = vec![String::from("--data"), String::from("/data")];
    line.extend(command_line.split_whitespace().map(str::to_owned));
    let env = |name: &str| match name {
        "THREAD_FLOW_TOKEN" => Some(token.to_owned()),
        _ => None,
    };
    match read(&line, "macos", &env) {
        Ok(Asked::Run(options)) => *options,
        other => panic!("{command_line:?} was not read as a run: {other:?}"),
    }
}

#[test]
fn every_combination_of_the_options_makes_the_plan_its_row_names() {
    let mut rows = PLANS.lines();
    assert_eq!(
        rows.next(),
        Some("command line,token,token from,scripts,model,log,trace")
    );
    let mut count = 0;
    rows.for_each(|row| {
        let cells: Vec<&str> = row.split(',').collect();
        let plan = plan(&options_of(cells[0], cells[1]));
        let model = plan.model.as_ref().map(model_name).unwrap_or_default();
        let made = [
            plan.token.word(),
            plan.scripts.word(),
            model.as_str(),
            plan.log.word(),
            plan.trace.word(),
        ];
        assert_eq!(made[..], cells[2..], "{row}");
        count += 1;
    });
    assert_eq!(count, 120);
}

/// The events one run's life writes through a log made from `command_line`.
fn written(command_line: &str) -> String {
    let kept = Kept::default();
    let out = kept.clone();
    let lines = subscriber_of(
        &plan(&options_of(command_line, "")),
        move || out.clone(),
        FileSlot::default(),
    );
    let _held = tracing::subscriber::set_default(lines);
    let tracer = Tracer::new();
    // info
    let _handled = tracer.taken(&Event::Host(FromHost::Ready {
        versions: String::new(),
    }));
    // verbose
    let _handled = tracer.taken(&Event::Host(FromHost::Ask {
        id: 1,
        run: String::from("card-1"),
        question: Question::Access {
            path: String::from("/work/a"),
        },
    }));
    // a network access, at info
    tracer.sent(
        "card-1",
        &Sent {
            method: String::from("POST"),
            host: String::from("openrouter.ai"),
            port: 443,
            path: String::from("/api/v1/chat/completions"),
            status: Some(503),
            ms: 40,
            error: None,
        },
    );
    // error
    tracer.fault(&Fault {
        at: String::from("2026-11-22T10:00:00Z"),
        part: Part::Host,
        kind: FaultKind::Other,
        card: Some(1),
        text: Some(String::from("Connection error.")),
    });
    let events: Vec<String> = kept
        .lines()
        .iter()
        .map(|line| {
            let read: Value = serde_json::from_str(line).expect("a line is JSON");
            read["event"].as_str().unwrap_or_default().to_owned()
        })
        .collect();
    events.join(" ")
}

#[test]
fn each_level_with_and_without_the_network_trace_writes_the_events_its_row_names() {
    let mut rows = LEVELS.lines();
    assert_eq!(rows.next(), Some("command line,events written"));
    let mut count = 0;
    rows.for_each(|row| {
        let cells: Vec<&str> = row.split(',').collect();
        assert_eq!(written(cells[0]), cells[1], "{row}");
        count += 1;
    });
    assert_eq!(count, 8);
}
