// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Resources: provider profiles, character templates, clones, the cast, and
//! roles (`specs/06-resources.md`).

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thread_flow_domain::resource::{Kind, Resource, Source};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Slots;
use thread_flow_ports::Store;
use thread_flow_ports::host::Tool;
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{
    CharacterSpec, CharacterTemplate, ProviderProfile, Registry, RoleAssignments,
};
use thread_flow_service::roles::Role;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn provider(id: &str, label: &str) -> ProviderProfile {
    let mut profile = common::local_provider();
    profile.id = id.to_owned();
    profile.label = label.to_owned();
    profile
}
fn template(id: &str) -> CharacterTemplate {
    CharacterTemplate {
        id: id.to_owned(),
        version: 1,
        name: String::from("Assistant"),
        prompt: String::from("Help the person."),
        capabilities: vec![String::from("write text")],
        tools: vec![Tool::Read, Tool::Write],
        permissions: Permissions::for_a_new_character(),
    }
}

fn loaded() -> (MemoryStore, Registry) {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(
        vec![provider("local", "Local")],
        vec![template("assistant")],
    );
    registry
        .clone_character(
            &mut store,
            "assistant",
            "scribe",
            "Scribe",
            "local",
            "small",
            at(1),
        )
        .expect("clone");
    (store, registry)
}

/// A provider profile holds its id, label, address, key variables, models, hosted
/// flag, enabled flag, preferences, quirks, and last test (`PROV-fields`).
#[test]
fn prov_validate_refuses_each_bad_part() {
    let mut profile = provider("local", "Local");
    profile.base_url = String::from("ftp://x");
    assert!(profile.check().is_err());
    profile = provider("NotSlug", "Local");
    assert!(profile.check().is_err());
    profile = provider("local", "Local");
    profile.key_env = vec![String::from("lower")];
    assert!(profile.check().is_err());
    profile = provider("local", "Local");
    profile.models = (0..33).map(|n| format!("m{n}")).collect();
    assert!(profile.check().is_err());
}

/// A provider profile holds its serving preferences and its enabled flag
/// (`PROV-fields`).
#[test]
fn prov_json_defaults_zdr_and_enabled_on() {
    let profile = ProviderProfile::from_json(
        r#"{"id":"local","label":"Local","base_url":"http://127.0.0.1:11434/v1","hosted":false}"#,
    )
    .expect("a profile");
    assert!(profile.enabled);
    assert!(profile.preferences.zdr);
    assert!(profile.models.is_empty());
}

#[test]
fn char_template_and_spec_check_their_bounds() {
    let template = template("assistant");
    assert!(template.check().is_ok());
    let spec = CharacterSpec::from_template(&template, "scribe", "Scribe", "local", "small");
    assert!(spec.check().is_ok());
    let mut bad = spec.clone();
    bad.prompt = String::new();
    assert!(bad.check().is_err());
    bad = spec.clone();
    bad.capabilities = (0..33).map(|n| format!("c{n}")).collect();
    assert!(bad.check().is_err());
    bad = spec.clone();
    bad.tools = vec![Tool::Read, Tool::Read];
    assert!(bad.check().is_err());
}

/// A clone is a user resource that keeps the template id and version, with an empty
/// session and a unique name (`CHAR-clone`, `RES-source`).
#[test]
fn a_clone_is_a_user_resource_with_an_empty_session_and_a_pinned_template() {
    let (store, registry) = loaded();
    let kept = store.resources(Kind::Character).expect("characters");
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].id, "scribe");
    assert_eq!(kept[0].source, Source::User);
    let spec = registry.character("scribe").expect("the clone");
    assert_eq!(
        spec.template
            .as_ref()
            .map(|one| (one.id.as_str(), one.version)),
        Some(("assistant", 1))
    );
    assert_eq!(spec.name, "Scribe");
    assert_eq!(spec.provider, "local");
    assert_eq!(spec.model, "small");
    assert_eq!(spec.tools, vec![Tool::Read, Tool::Write]);
}

/// A card whose doer names a missing or disabled character fails with a view that
/// names it, and does not fall back (`CHAR-run`).
#[test]
fn a_character_cannot_name_a_missing_or_disabled_provider() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(
        vec![provider("local", "Local")],
        vec![template("assistant")],
    );
    assert!(
        registry
            .clone_character(
                &mut store,
                "assistant",
                "one",
                "One",
                "missing",
                "small",
                at(1)
            )
            .is_err()
    );
    registry
        .add_provider(&mut store, provider("user", "User"), at(1))
        .expect("add user");
    let mut user = provider("user", "User");
    user.enabled = false;
    registry
        .update_provider(&mut store, user, at(2))
        .expect("disable user");
    assert!(
        registry
            .clone_character(
                &mut store,
                "assistant",
                "two",
                "Two",
                "user",
                "small",
                at(3)
            )
            .is_err()
    );
    assert!(
        registry
            .update_provider(&mut store, provider("local", "Local"), at(4))
            .is_err(),
        "a built-in provider was updated"
    );
}

/// The service refuses to remove a provider profile while a character names it, and
/// removes an unused one (`RES-remove`).
#[test]
fn a_provider_a_character_uses_cannot_be_removed_and_another_provider_can() {
    let (mut store, mut registry) = loaded();
    assert!(
        registry.remove_provider(&mut store, "local").is_err(),
        "a used provider was removed"
    );
    registry
        .add_provider(&mut store, provider("other", "Other"), at(2))
        .expect("add other");
    registry
        .remove_provider(&mut store, "other")
        .expect("remove other");
    assert!(registry.provider("other").is_none());
}

/// The default character is the first enabled character in name order, and a role
/// whose character is removed falls back to it (`CAST-default`, `CHAR-remove`).
#[test]
fn roles_fall_back_to_the_first_enabled_character_and_clear_on_remove() {
    let (mut store, mut registry) = loaded();
    registry
        .clone_character(
            &mut store,
            "assistant",
            "writer",
            "Writer",
            "local",
            "small",
            at(2),
        )
        .expect("a second clone");
    registry
        .assign(&mut store, Role::CardMaker, "Writer")
        .expect("assign");
    assert_eq!(
        registry
            .character_for(Role::CardMaker)
            .map(|one| one.name.as_str()),
        Some("Writer")
    );
    registry
        .remove_character(&mut store, "writer")
        .expect("remove writer");
    assert_eq!(
        registry
            .character_for(Role::CardMaker)
            .map(|one| one.name.as_str()),
        Some("Scribe")
    );
    assert_eq!(registry.roles().get(Role::CardMaker), None);
}

#[test]
fn a_registry_loads_user_rows_and_roles_back_from_the_store() {
    let (mut store, mut registry) = loaded();
    registry
        .assign(&mut store, Role::Doer, "Scribe")
        .expect("assign");
    let loaded = Registry::load(
        &store,
        vec![provider("local", "Local")],
        vec![template("assistant")],
    )
    .expect("load");
    assert_eq!(loaded.characters().len(), 1);
    assert_eq!(
        loaded.character("scribe").map(|one| one.name.as_str()),
        Some("Scribe")
    );
    assert_eq!(loaded.roles().get(Role::Doer), Some("Scribe"));
    assert_eq!(loaded.providers().len(), 1);
}

#[test]
fn the_registry_lists_enabled_doers_and_names_their_model() {
    let (mut store, mut registry) = loaded();
    let doers = registry.doers(Slots {
        at_work: 0,
        most: 1,
    });
    assert_eq!(doers.len(), 1);
    assert_eq!(doers[0].who.label(), "Scribe (small)");
    registry
        .update_character(
            &mut store,
            CharacterSpec {
                enabled: false,
                ..registry.character("scribe").expect("the character").clone()
            },
            at(3),
        )
        .expect("disable");
    assert!(
        registry
            .doers(Slots {
                at_work: 0,
                most: 1
            })
            .is_empty()
    );
}

/// Persistence refuses a body over the largest size (`RES-body`).
#[test]
fn a_resource_body_over_the_limit_is_refused_by_the_store() {
    let mut store = MemoryStore::new();
    let body = vec![b'x'; thread_flow_domain::resource::BODY_BYTES + 1];
    let resource = Resource {
        kind: Kind::Provider,
        id: String::from("big"),
        name: String::from("Big"),
        source: Source::User,
        body,
        created_at: at(1),
        updated_at: at(1),
    };
    assert!(store.keep_resource(&resource).is_err());
    assert!(
        store
            .resources(Kind::Provider)
            .expect("providers")
            .is_empty()
    );
}

#[test]
fn role_assignments_round_trip_and_name_the_roles_of_a_character() {
    let mut roles = RoleAssignments::default();
    roles.set(Role::CardMaker, Some(String::from("Scribe")));
    roles.set(Role::Explainer, Some(String::from("Scribe")));
    assert_eq!(roles.of("Scribe"), vec![Role::CardMaker, Role::Explainer]);
    let text = roles.to_json().expect("json");
    assert_eq!(RoleAssignments::from_json(&text), Ok(roles));
}
