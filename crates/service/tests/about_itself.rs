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

mod common;

use common::{Kit, local_provider};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Model, ToHost};
use thread_flow_protocol::{DoerChoice, Intent};
use thread_flow_service::context;
use thread_flow_service::core::Settings;
use thread_flow_service::resources::{ProviderProfile, Registry};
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

/// `RUN-today`: a run is told the date from the service's clock, since a
/// model knows only the dates of its training.
#[test]
fn a_run_is_told_todays_date_after_what_it_is() {
    let system = first_system(vec![local_provider()], "local");
    let date = "Today's date is 2026-11-21 (UTC).";
    let about = system.find("You are a character").expect("about itself");
    let today = system.find(date).expect("the date");
    assert!(about < today, "{system}");
    assert!(!system.contains("12:00"), "only the date: {system}");
}

#[test]
fn a_run_whose_provider_the_registry_does_not_hold_is_told_the_date_still() {
    let system = first_system(vec![local_provider()], "gone");
    assert!(
        system.starts_with("Today's date is 2026-11-21 (UTC).\n"),
        "{system}"
    );
}

#[test]
fn an_explanation_is_told_the_date_too() {
    let mut kit = common::kit_up();
    let card = kit.new_card("Plan the gathering", DoerChoice::Person, &[]);
    kit.intent(Intent::Explain { card });
    let system = kit.system_of(&explain_id(card));
    assert!(
        system.contains("Today's date is 2026-11-21 (UTC)."),
        "{system}"
    );
}

#[test]
fn the_date_is_the_utc_day_the_clock_reads() {
    let late = UNIX_EPOCH + Duration::from_secs(1_795_262_400 + 11 * 3600 + 59 * 60);
    assert_eq!(context::today(late), "Today's date is 2026-11-21 (UTC).");
    let next = late + Duration::from_secs(60);
    assert_eq!(context::today(next), "Today's date is 2026-11-22 (UTC).");
}

/// `RUN-not-known`: a small model asked what it was not shown guesses,
/// unless it is told that not knowing is an answer.
#[test]
fn the_card_maker_is_told_not_to_assert_what_it_was_not_shown_after_the_date() {
    let system = first_system(vec![local_provider()], "local");
    let today = system.find("Today's date is").expect("the date");
    let rule = system.find(context::NOT_KNOWN).expect("the rule");
    assert!(today < rule, "{system}");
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
