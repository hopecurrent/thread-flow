// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The program's registry: built-in profiles, templates, the first seed, and
//! the id a character name makes (`specs/06-resources.md`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Store;
use thread_flow_ports::host::Model;
use thread_flow_server::registry::{builtin_providers, id_for, seed, templates};
use thread_flow_service::resources::{BOOTSTRAP, Registry};
use thread_flow_service::roles::Role;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn model(provider: &str, name: &str) -> Model {
    Model {
        provider: provider.to_owned(),
        model: name.to_owned(),
    }
}

#[test]
fn the_builtin_profiles_are_the_chat_hosts_and_omit_the_decisions_wire() {
    let profiles = builtin_providers().expect("profiles");
    let ids: Vec<&str> = profiles.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, vec!["openrouter", "llamacpp", "ollama"]);
    assert!(profiles.iter().any(|one| one.hosted));
    assert!(profiles.iter().any(|one| !one.hosted));
    assert!(profiles.iter().all(|one| one.enabled));
}

#[test]
fn the_builtin_templates_load_and_pass_their_checks() {
    let templates = templates().expect("templates");
    assert_eq!(
        templates
            .iter()
            .map(|one| one.id.as_str())
            .collect::<Vec<_>>(),
        vec!["assistant", "auditor", "coder"]
    );
    assert!(templates.iter().all(|one| one.version == 1));
    assert!(
        templates
            .iter()
            .find(|one| one.id == "coder")
            .is_some_and(|one| one.capabilities.iter().any(|c| c == "write code"))
    );
}

#[test]
fn a_name_makes_a_resource_id() {
    assert_eq!(id_for("Example User"), "example-user");
    assert_eq!(id_for("  "), "character");
    assert_eq!(id_for("1st"), "character-1st");
    assert_eq!(id_for("a/b"), "a-b");
    assert_eq!(id_for(&"x".repeat(100)).len(), 64);
}

#[test]
fn the_first_seed_makes_one_character_and_fills_the_roles_once() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(
        builtin_providers().expect("profiles"),
        templates().expect("templates"),
    );
    assert!(
        seed(
            &mut store,
            &mut registry,
            Some(&model("openrouter", "small")),
            "Example",
            at(1),
        )
        .expect("the seed")
    );
    assert_eq!(registry.characters().len(), 1);
    let one = &registry.characters()[0];
    assert_eq!(
        (one.name.as_str(), one.provider.as_str(), one.model.as_str()),
        ("Example", "openrouter", "small")
    );
    for role in Role::ALL {
        assert_eq!(registry.roles().get(role), Some("Example"));
    }
    assert!(store.setting(BOOTSTRAP).expect("the marker").is_some());
    assert!(
        !seed(
            &mut store,
            &mut registry,
            Some(&model("openrouter", "small")),
            "Example",
            at(2),
        )
        .expect("a second seed")
    );
}

#[test]
fn no_model_or_a_provider_that_is_not_builtin_seeds_nothing() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(
        builtin_providers().expect("profiles"),
        templates().expect("templates"),
    );
    assert!(!seed(&mut store, &mut registry, None, "Example", at(1)).expect("no model"));
    assert!(
        !seed(
            &mut store,
            &mut registry,
            Some(&model("mine", "small")),
            "Example",
            at(1),
        )
        .expect("not built in")
    );
    assert!(registry.characters().is_empty());
    assert!(store.setting(BOOTSTRAP).expect("the marker").is_none());
}
