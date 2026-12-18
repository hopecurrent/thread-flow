// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! `RUN-about-itself`: a run is told where its model runs, as its provider's
//! profile states it, because a model guesses otherwise from its training,
//! and a person who asks must not be told their words went to a company's
//! servers when they did not, or the reverse.

mod common;

use common::{Kit, local_provider};
use std::sync::{Arc, Mutex};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Model, ToHost};
use thread_flow_protocol::Intent;
use thread_flow_service::core::Settings;
use thread_flow_service::resources::{ProviderProfile, Registry};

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
