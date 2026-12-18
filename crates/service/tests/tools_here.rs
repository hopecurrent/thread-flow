// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `RUN-tools-here`: a run is handed only the tools that can work on this
//! device, because a small model handed one that is refused when called
//! calls it again and again.

mod common;

use common::{Kit, settings};
use thread_flow_ports::host::{ToHost, Tool};
use thread_flow_protocol::DoerChoice;
use thread_flow_service::core::Settings;

/// The first doer run's record, on a device where scripts can run or not,
/// for a character whose tools include `run`.
fn first_run(scripts: bool) -> ToHost {
    let mut kit: Kit = common::kit_with(Settings {
        tools: vec![Tool::Read, Tool::Edit, Tool::Run],
        scripts,
        ..settings()
    });
    kit.ready();
    let card = kit.new_card("run the tests", DoerChoice::Character, &[]);
    kit.run_record(card)
}

fn tools_of(record: ToHost) -> Vec<Tool> {
    match record {
        ToHost::Run { tools, .. } => tools,
        other => panic!("a run, not {other:?}"),
    }
}

#[test]
fn a_run_is_handed_run_where_scripts_can_run() {
    let tools = tools_of(first_run(true));
    assert!(tools.contains(&Tool::Run), "{tools:?}");
}

#[test]
fn a_run_is_not_handed_run_where_no_script_can_run() {
    let tools = tools_of(first_run(false));
    assert!(!tools.contains(&Tool::Run), "{tools:?}");
    assert_eq!(tools, vec![Tool::Read, Tool::Edit, Tool::Ask]);
}
