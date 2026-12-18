// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `RUN-tools-here`: a run is handed only the tools that can work on this
//! device, because a small model handed one that is refused when called
//! calls it again and again; `RUN-told-off`: and it is told, in one line,
//! what is off and why.

mod common;

use common::{Kit, local_provider, settings};
use std::sync::{Arc, Mutex};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Model, ToHost, Tool};
use thread_flow_protocol::{DoerChoice, Intent};
use thread_flow_service::context;
use thread_flow_service::core::Settings;
use thread_flow_service::resources::Registry;
use thread_flow_service::runs::explain_id;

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

fn system_of(record: ToHost) -> String {
    match record {
        ToHost::Run { system, .. } => system,
        other => panic!("a run, not {other:?}"),
    }
}

/// `RUN-told-off`: a run told why `run` is not there does not go looking
/// for it.
#[test]
fn a_run_without_run_is_told_why_before_its_rules() {
    let system = system_of(first_run(false));
    let line = "You cannot run scripts on this device: no sandbox is set up.";
    assert!(
        system.starts_with(&format!("{line}\n\n{}", context::RULES)),
        "{system}"
    );
    assert_eq!(system.matches(line).count(), 1, "{system}");
}

#[test]
fn a_run_with_nothing_off_is_told_nothing_of_it() {
    let system = system_of(first_run(true));
    assert!(!system.contains("You cannot"), "{system}");
    assert!(!system.contains("sandbox"), "{system}");
}

#[test]
fn a_run_whose_character_has_no_run_is_told_nothing_of_scripts() {
    let mut kit: Kit = common::kit_with(Settings {
        tools: vec![Tool::Read],
        scripts: false,
        ..settings()
    });
    kit.ready();
    let card = kit.new_card("read the notes", DoerChoice::Character, &[]);
    let system = system_of(kit.run_record(card));
    assert!(!system.contains("scripts"), "{system}");
}

#[test]
fn an_explanation_is_told_nothing_of_tools_where_scripts_cannot_run() {
    let mut kit: Kit = common::kit_with(Settings {
        tools: vec![Tool::Read, Tool::Run],
        scripts: false,
        ..settings()
    });
    kit.ready();
    let card = kit.new_card("Plan the gathering", DoerChoice::Person, &[]);
    kit.intent(Intent::Explain { card });
    let system = kit
        .host
        .records()
        .into_iter()
        .find_map(|record| match record {
            ToHost::Run { run, system, .. } if run == explain_id(card) => Some(system),
            _ => None,
        })
        .expect("an explain run");
    assert!(!system.contains("scripts"), "{system}");
    assert!(!system.contains("sandbox"), "{system}");
}

#[test]
fn what_is_off_comes_after_what_a_run_is_told_about_itself() {
    let registry = Registry::load(&MemoryStore::new(), vec![local_provider()], Vec::new())
        .expect("a registry");
    let mut kit: Kit = common::kit_with(Settings {
        model: Some(Model {
            provider: String::from("local"),
            model: String::from("model"),
        }),
        registry: Arc::new(Mutex::new(registry)),
        tools: vec![Tool::Read, Tool::Run],
        scripts: false,
        ..settings()
    });
    kit.ready();
    let card = kit.new_card("run the tests", DoerChoice::Character, &[]);
    let system = system_of(kit.run_record(card));
    let about = system
        .find("You are a character in Thread Flow")
        .expect("about itself");
    let off = system.find("You cannot run scripts").expect("what is off");
    let rules = system.find(context::RULES).expect("the rules");
    assert!(about < off && off < rules, "{system}");
}
