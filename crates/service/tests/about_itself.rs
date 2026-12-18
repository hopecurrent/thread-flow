// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `RUN-about-itself`: a run is told where its model runs, as its provider's
//! profile states it, because a model guesses otherwise from its training,
//! and a person who asks must not be told their words went to a company's
//! servers when they did not, or the reverse. `RUN-today`: and the date.
//! `RUN-not-known`: and that what it was not shown it does not assert.
//! And who it is: its character's name and its role's work, so "who are
//! you" has a true answer, and not its model's maker's name.

mod common;

use common::{Kit, at, local_provider, settings};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Model, ToHost, Tool};
use thread_flow_protocol::{DoerChoice, Intent};
use thread_flow_service::context;
use thread_flow_service::core::Settings;
use thread_flow_service::resources::{CharacterTemplate, ProviderProfile, Registry};
use thread_flow_service::roles::Role;
use thread_flow_service::runs::{explain_id, run_id};

/// A hosted provider, by the name a person reads.
fn hosted_provider() -> ProviderProfile {
    ProviderProfile {
        id: String::from("far"),
        label: String::from("Far Away"),
        base_url: String::from("https://far.example/v1"),
        hosted: true,
        ..local_provider()
    }
}

/// The instructions of the card maker's first run, with the model on
/// `provider`, whose registry holds `providers`.
fn first_system(providers: Vec<ProviderProfile>, provider: &str) -> String {
    let registry = Registry::load(&MemoryStore::new(), providers, Vec::new()).expect("a registry");
    let mut kit: Kit = common::kit_with(Settings {
        model: Some(Model {
            provider: provider.to_owned(),
            model: String::from("model"),
        }),
        registry: Arc::new(Mutex::new(registry)),
        ..common::settings()
    });
    kit.ready();
    kit.intent(Intent::Say {
        card: None,
        text: String::from("book the hall"),
        request: String::from("k1"),
    });
    kit.host
        .records()
        .into_iter()
        .find_map(|record| match record {
            ToHost::Run { system, .. } => Some(system),
            _ => None,
        })
        .expect("a run")
}

#[test]
fn a_run_on_a_local_provider_is_told_its_model_runs_on_this_device() {
    let system = first_system(vec![local_provider(), hosted_provider()], "local");
    assert!(
        system.starts_with("You are a character in Thread Flow"),
        "{system}"
    );
    assert!(system.contains("runs on this device"), "{system}");
    assert!(!system.contains("Far Away"), "{system}");
}

#[test]
fn a_run_on_a_hosted_provider_is_told_the_providers_name() {
    let system = first_system(vec![local_provider(), hosted_provider()], "far");
    assert!(
        system.contains("runs at the hosted provider Far Away"),
        "{system}"
    );
    assert!(!system.contains("this device"), "{system}");
}

#[test]
fn a_run_on_a_provider_the_registry_does_not_hold_is_told_nothing_of_where() {
    let system = first_system(vec![local_provider()], "gone");
    assert!(!system.contains("Your model runs"), "{system}");
}

/// A core whose cast holds one character, Tiny, on the local provider.
fn kit_with_tiny() -> Kit {
    let template = CharacterTemplate {
        id: String::from("helper"),
        version: 1,
        name: String::from("Helper"),
        prompt: String::from("Help the person."),
        capabilities: vec![String::from("write text")],
        tools: vec![Tool::Read],
        permissions: thread_flow_service::permissions::Permissions::for_a_new_character(),
    };
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(vec![local_provider()], vec![template]);
    registry
        .clone_character(&mut store, "helper", "tiny", "Tiny", "local", "small", at())
        .expect("Tiny joins the cast");
    let mut kit = common::kit_with(Settings {
        character: String::from("Tiny"),
        registry: Arc::new(Mutex::new(registry)),
        ..settings()
    });
    kit.ready();
    kit
}

/// `RUN-about-itself`: a character's run is told its name and its role's
/// one-line work, and that its model's maker is not its name.
#[test]
fn a_characters_run_is_told_its_name_and_its_roles_work() {
    let mut kit = kit_with_tiny();
    let card = kit.new_card("book the hall", DoerChoice::Character, &[]);
    let system = kit.system_of(&run_id(card));
    let first = format!(
        "You are Tiny, a character in Thread Flow, working for one person. Your part is the doer, which {}.",
        Role::Doer.work()
    );
    assert!(system.starts_with(&first), "{system}");
    assert!(system.contains(context::NOT_ITS_MAKER), "{system}");
}

#[test]
fn the_card_maker_is_told_its_characters_name_and_its_part() {
    let mut kit = kit_with_tiny();
    kit.intent(Intent::Say {
        card: None,
        text: String::from("book the hall"),
        request: String::from("k1"),
    });
    let system = kit
        .host
        .records()
        .into_iter()
        .find_map(|record| match record {
            ToHost::Run { system, .. } => Some(system),
            _ => None,
        })
        .expect("a run");
    assert!(system.starts_with("You are Tiny, a character"), "{system}");
    assert!(system.contains("Your part is the card maker"), "{system}");
}

/// A run that is no character's, the explainer's, is told its role alone.
#[test]
fn an_explanation_is_told_its_role_and_no_name() {
    let mut kit = kit_with_tiny();
    let card = kit.new_card("Plan the gathering", DoerChoice::Person, &[]);
    kit.intent(Intent::Explain { card });
    let system = kit.system_of(&explain_id(card));
    assert!(
        system.starts_with(
            "You are a character in Thread Flow, working for one person. Your part is the explainer"
        ),
        "{system}"
    );
    assert!(!system.contains("Tiny"), "{system}");
}

#[test]
fn a_name_is_told_on_one_line() {
    let told = context::about_itself(Some("  Tiny\n  Tim "), Role::Dealer, None);
    assert!(told.starts_with("You are Tiny Tim, a character"), "{told}");
    assert!(!told.contains('\n'), "{told}");
}

/// `RUN-today`: a run is told the date from the service's clock, since a
/// model knows only the dates of its training.
#[test]
fn a_run_is_told_todays_date_after_what_it_is() {
    let system = first_system(vec![local_provider()], "local");
    let date = "Today's date is 2026-11-21.";
    let about = system.find("You are a character").expect("about itself");
    let today = system.find(date).expect("the date");
    assert!(about < today, "{system}");
    assert!(!system.contains("12:00"), "only the date: {system}");
}

#[test]
fn a_run_whose_provider_the_registry_does_not_hold_is_told_the_date_still() {
    let system = first_system(vec![local_provider()], "gone");
    assert!(
        system.starts_with("You are a character in Thread Flow"),
        "{system}"
    );
    assert!(
        system.contains("\nToday's date is 2026-11-21.\n"),
        "{system}"
    );
}

#[test]
fn an_explanation_is_told_the_date_too() {
    let mut kit = common::kit_up();
    let card = kit.new_card("Plan the gathering", DoerChoice::Person, &[]);
    kit.intent(Intent::Explain { card });
    let system = kit.system_of(&explain_id(card));
    assert!(system.contains("Today's date is 2026-11-21."), "{system}");
}

/// `RUN-today`: the date is the person's day where the device is, not
/// UTC's, which near midnight is another day; it names no zone.
#[test]
fn the_date_is_the_day_where_the_device_is() {
    let late = UNIX_EPOCH + Duration::from_secs(1_795_262_400 + 11 * 3600 + 59 * 60);
    assert_eq!(context::today(late, 0), "Today's date is 2026-11-21.");
    let next = late + Duration::from_secs(60);
    assert_eq!(context::today(next, 0), "Today's date is 2026-11-22.");
    assert_eq!(context::today(next, -3600), "Today's date is 2026-11-21.");
    assert_eq!(
        context::today(late, 9 * 3600),
        "Today's date is 2026-11-22."
    );
}

#[test]
fn a_run_is_told_the_day_the_clock_reads_where_the_device_is() {
    let mut kit = common::kit_up();
    kit.clock.set_offset(13 * 3600);
    let card = kit.new_card("book the hall", DoerChoice::Character, &[]);
    let system = kit.system_of(&run_id(card));
    assert!(system.contains("Today's date is 2026-11-22.\n"), "{system}");
    assert!(!system.contains("UTC"), "{system}");
}

/// `RUN-not-known`: a small model asked what it was not shown guesses,
/// unless it is told that not knowing is an answer.
#[test]
fn the_card_maker_is_told_not_to_assert_what_it_was_not_shown_before_the_date() {
    let system = first_system(vec![local_provider()], "local");
    let today = system.find("Today's date is").expect("the date");
    let rule = system.find(context::NOT_KNOWN).expect("the rule");
    assert!(rule < today, "{system}");
    assert_eq!(system.matches(context::NOT_KNOWN).count(), 1, "{system}");
}

#[test]
fn a_doer_is_told_not_to_assert_what_it_was_not_shown() {
    let mut kit = common::kit_up();
    let card = kit.new_card("book the hall", DoerChoice::Character, &[]);
    let system = kit.system_of(&run_id(card));
    assert_eq!(system.matches(context::NOT_KNOWN).count(), 1, "{system}");
}

#[test]
fn an_explanation_is_told_it_once_and_its_rules_do_not_say_it_again() {
    let mut kit = common::kit_up();
    let card = kit.new_card("Plan the gathering", DoerChoice::Person, &[]);
    kit.intent(Intent::Explain { card });
    let system = kit.system_of(&explain_id(card));
    assert_eq!(system.matches(context::NOT_KNOWN).count(), 1, "{system}");
    assert_eq!(system.matches("do not know").count(), 1, "{system}");
}

#[test]
fn no_role_s_rules_say_it_again() {
    for rules in [
        context::RULES,
        context::DRAFT_RULES,
        context::EXPLAIN_RULES,
        context::ADVICE_RULES,
    ] {
        assert!(!rules.contains("do not know"), "{rules}");
    }
}

/// A doer's run on a local provider, whose character holds `run` on a device
/// where no script can run: a run told every line there is.
fn doer_system() -> String {
    let mut kit: Kit = common::kit_with(common::on_a_local_provider(Settings {
        tools: vec![Tool::Read, Tool::Run, Tool::LookUp],
        scripts: false,
        ..settings()
    }));
    kit.ready();
    let card = kit.new_card("book the hall", DoerChoice::Character, &[]);
    kit.system_of(&run_id(card))
}

/// `RUN-told-order`: what never changes comes first and what changes last,
/// so a prompt's cache holds the longest start, and all of it is small enough
/// for a model that reads 16k tokens.
#[test]
fn what_a_run_is_told_keeps_what_never_changes_first() {
    let system = doer_system();
    let (told, rules) = system
        .split_once("\n\n")
        .expect("what it is told, then its rules");
    assert!(rules.starts_with(context::RULES), "{system}");
    let order = [
        "You are a character in Thread Flow",
        context::THREAD_FLOW,
        context::NOT_KNOWN,
        "A tool result keeps its first 400 lines",
        context::LOOK_IT_UP,
        "Today's date is",
        "You cannot run scripts on this device",
    ];
    let lines: Vec<&str> = told.lines().collect();
    assert_eq!(lines.len(), order.len(), "{told}");
    for (line, start) in lines.iter().zip(order) {
        assert!(line.starts_with(start), "{start} in {told}");
    }
    let words = told.split_whitespace().count();
    assert!(words < 200, "{words} words: {told}");
}

/// `RUN-limits`: a run handed tools is told how much it reads at once, from
/// the cap the context keeps, so it reads a long file in parts.
#[test]
fn a_run_with_tools_is_told_a_long_result_is_cut() {
    let system = first_system(vec![local_provider()], "local");
    assert!(system.contains(&context::limits()), "{system}");
    assert!(
        context::limits().contains(&context::TOOL_RESULT_LINES.to_string()),
        "{}",
        context::limits()
    );
}

/// `RUN-told-look-up`: a run handed `look-up` is told to look Thread Flow up before it answers
/// from memory, and a run with tools but not that one is told nothing of it.
#[test]
fn a_run_is_told_of_look_up_only_when_it_has_the_tool() {
    assert!(doer_system().contains(context::LOOK_IT_UP));
    let system = first_system(vec![local_provider()], "local");
    assert!(system.contains(&context::limits()), "{system}");
    assert!(!system.contains("look-up"), "{system}");
}

#[test]
fn a_run_with_no_tools_is_told_nothing_of_it() {
    let mut kit = common::kit_up();
    let card = kit.new_card("Plan the gathering", DoerChoice::Person, &[]);
    kit.intent(Intent::Explain { card });
    let system = kit.system_of(&explain_id(card));
    assert!(!system.contains("tool result"), "{system}");
}
