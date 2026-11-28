// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Baselines of the log: each of the core's scenarios
//! (`crates/service/tests/scenarios/`) played through the program's traced ports
//! and its tracer, as the dispatcher plays an event, with the log at its most.
//! The event stream is kept with what changes from run to run taken out: the
//! time, the file and line, durations, and trace ids, each of which becomes
//! its order of first sight. A change in what the log says is a diff a person
//! reviews (`cargo insta review`).

mod common;

use common::capture;
use rstest::rstest;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thread_flow_server::log::{Level, Trace};
use thread_flow_server::trace::{TracedHost, TracedRunner, TracedSource, Tracer};
use thread_flow_service::core::{Core, Ports};
use thread_flow_testkit::scenario::Scenario;

/// The fields that change from run to run, left out.
const VARYING: [&str; 4] = ["timestamp", "file", "line", "ms"];

/// `value` with what varies taken out, at every depth: the varying fields
/// gone, and each trace id as its order of first sight in `traces`.
fn steady_value(value: &mut Value, traces: &mut HashMap<String, String>) {
    match value {
        Value::Object(fields) => {
            for field in VARYING {
                fields.remove(field);
            }
            if let Some(Value::String(trace)) = fields.get_mut("trace") {
                let next = format!("trace-{}", traces.len() + 1);
                *trace = traces.entry(trace.clone()).or_insert(next).clone();
            }
            for inner in fields.values_mut() {
                steady_value(inner, traces);
            }
        }
        Value::Array(items) => {
            for item in items {
                steady_value(item, traces);
            }
        }
        _ => {}
    }
}

/// Each line with what varies taken out, one compact JSON object to a line.
fn steady(lines: Vec<Value>) -> String {
    let mut traces = HashMap::new();
    lines
        .into_iter()
        .map(|mut line| {
            steady_value(&mut line, &mut traces);
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The scenario played as the dispatcher plays each event, and the log.
fn logged(scenario: &Scenario) -> String {
    let kept = capture(Level::Verbose, Trace::WithNetwork);
    let tracer = Tracer::new();
    let ports = scenario.fake_ports();
    let ports = Ports {
        host: Box::new(TracedHost::new(ports.host, tracer.clone())),
        source: Box::new(TracedSource::new(ports.source, tracer.clone())),
        runner: Box::new(TracedRunner::new(ports.runner, tracer.clone())),
        ..ports
    };
    let mut core = Core::new(ports, scenario.settings());
    for event in &scenario.events {
        let handling = tracer.taken(event);
        let _inside = handling.enter();
        core.handle(event.clone());
        for fault in core.take_faults() {
            tracer.fault(&fault);
        }
    }
    steady(kept.read())
}

#[rstest]
fn the_log_of_each_scenario_reads_as_kept(
    #[files("../service/tests/scenarios/*.json")] file: PathBuf,
) {
    let name = file
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("a name");
    let scenario = Scenario::read(&file).expect("the scenario reads");
    insta::with_settings!({ snapshot_path => Path::new("trace_baselines"), prepend_module_to_snapshot => false }, {
        insta::assert_snapshot!(name, logged(&scenario));
    });
}
