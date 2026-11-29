// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The Settings screen's view and operations (`specs/06-resources.md`, section
//! 2.5).

mod common;

use std::sync::{Arc, Mutex};
use thread_flow_domain::resource::Kind;
use thread_flow_ports::Store;
use thread_flow_ports::host::{ToHost, Tool};
use thread_flow_protocol::{
    CharacterInput, DoerChoice, Intent, PermissionRow, ProviderInput, RoleName, SettingsOp,
    SettingsView, View, ViewRef,
};
use thread_flow_service::core::{Event, Settings};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{CharacterTemplate, Registry};

fn template() -> CharacterTemplate {
    CharacterTemplate {
        id: String::from("assistant"),
        version: 1,
        name: String::from("Assistant"),
        prompt: String::from("Help the person."),
        capabilities: vec![String::from("write text")],
        tools: vec![Tool::Read, Tool::Write],
        permissions: Permissions::for_a_new_character(),
    }
}

fn settings() -> Settings {
    let registry = Registry::new(vec![common::local_provider()], vec![template()]);
    Settings {
        registry: Arc::new(Mutex::new(registry)),
        ..common::settings()
    }
}

fn shown(kit: &mut common::Kit, op: SettingsOp) -> SettingsView {
    let views = kit.core.handle(Event::Intent(Intent::Settings { op }));
    views
        .into_iter()
        .find_map(|view| match view {
            View::Settings(view) => Some(view),
            _ => None,
        })
        .expect("the Settings view")
}

fn open(kit: &mut common::Kit) -> SettingsView {
    let views = kit.core.handle(Event::Intent(Intent::Show {
        view: ViewRef::Settings,
    }));
    match views.into_iter().next() {
        Some(View::Settings(view)) => view,
        other => panic!("the Settings view, not {other:?}"),
    }
}

fn clone_scribe(kit: &mut common::Kit) -> SettingsView {
    shown(
        kit,
        SettingsOp::CloneCharacter {
            template: String::from("assistant"),
            id: String::from("scribe"),
            name: String::from("Scribe"),
            provider: String::from("local"),
            model: String::from("small"),
        },
    )
}

fn provider_input() -> ProviderInput {
    ProviderInput {
        id: String::from("mine"),
        label: String::from("Mine"),
        base_url: String::from("https://example.invalid/v1"),
        key_env: vec![String::from("MINE_KEY")],
        base_env: Vec::new(),
        models: vec![String::from("small")],
        hosted: true,
        enabled: true,
    }
}

/// The settings view holds every built-in and user provider, every template and
/// character, every role assignment, and every mailbox account (`SET-view`).
#[test]
fn the_settings_view_lists_builtin_providers_and_templates() {
    let mut kit = common::kit_with(settings());
    let view = open(&mut kit);
    assert_eq!(view.providers.len(), 1);
    assert_eq!(view.providers[0].id, "local");
    assert_eq!(
        view.providers[0].source,
        thread_flow_protocol::SourceName::Builtin
    );
    assert_eq!(view.templates.len(), 1);
    assert_eq!(view.templates[0].id, "assistant");
    assert_eq!(view.roles.len(), 4);
}

/// The settings intent adds a provider profile, and the next list and call use it
/// without a restart (`SET-intent`, `PROV-live`).
#[test]
fn add_provider_writes_the_resource_and_the_view_lists_it() {
    let mut kit = common::kit_with(settings());
    let view = shown(
        &mut kit,
        SettingsOp::AddProvider {
            profile: provider_input(),
        },
    );
    assert!(view.providers.iter().any(|one| one.id == "mine"));
    let kept = kit
        .store
        .resource(Kind::Provider, "mine")
        .expect("the provider")
        .expect("the provider row");
    assert_eq!(kept.source, thread_flow_domain::resource::Source::User);
}

/// The settings intent tests a provider profile and keeps the result it found
/// (`SET-intent`, `PROV-test`).
#[test]
fn test_provider_records_the_result_and_keeps_it() {
    let mut kit = common::kit_with(settings());
    shown(
        &mut kit,
        SettingsOp::AddProvider {
            profile: provider_input(),
        },
    );
    let view = shown(
        &mut kit,
        SettingsOp::TestProvider {
            id: String::from("mine"),
        },
    );
    let row = view
        .providers
        .iter()
        .find(|one| one.id == "mine")
        .expect("the provider");
    assert!(row.last_test.as_ref().is_some_and(|test| test.ok));
    let kept = kit
        .store
        .resource(Kind::Provider, "mine")
        .expect("the store")
        .expect("the provider row");
    let text = String::from_utf8(kept.body).expect("text");
    assert!(text.contains("the fake answered"));
}

/// The settings intent clones a character and assigns it to a role
/// (`SET-intent`).
#[test]
fn clone_character_and_assign_role_show_up_in_the_view() {
    let mut kit = common::kit_with(settings());
    let view = clone_scribe(&mut kit);
    assert_eq!(view.characters.len(), 1);
    assert_eq!(view.characters[0].name, "Scribe");
    let view = shown(
        &mut kit,
        SettingsOp::AssignRole {
            role: RoleName::CardMaker,
            character: String::from("Scribe"),
        },
    );
    let role = view
        .roles
        .iter()
        .find(|one| one.role == RoleName::CardMaker)
        .expect("the role");
    assert_eq!(role.character.as_deref(), Some("Scribe"));
    assert!(
        kit.store
            .resources(Kind::Character)
            .expect("characters")
            .iter()
            .any(|one| one.id == "scribe")
    );
}

/// A person edits a user character's name, prompt, capabilities, tools,
/// permissions, provider, model, and enabled state (`CHAR-edit`, `SET-intent`).
#[test]
fn update_character_replaces_the_resource() {
    let mut kit = common::kit_with(settings());
    clone_scribe(&mut kit);
    let view = shown(
        &mut kit,
        SettingsOp::UpdateCharacter {
            character: CharacterInput {
                id: String::from("scribe"),
                name: String::from("Writer"),
                provider: String::from("local"),
                model: String::from("large"),
                prompt: String::from("Write well."),
                capabilities: vec![String::from("write text")],
                tools: vec![String::from("read")],
                permissions: vec![PermissionRow {
                    action: thread_flow_protocol::ActionKind::CallAi,
                    permission: thread_flow_protocol::Permission::Alone,
                }],
                enabled: true,
            },
        },
    );
    let one = view
        .characters
        .iter()
        .find(|one| one.id == "scribe")
        .expect("the character");
    assert_eq!(one.name, "Writer");
    assert_eq!(one.model, "large");
    assert_eq!(one.tools, vec![String::from("read")]);
}

/// A settings operation that does not fit fails with a `Failed` view and changes
/// nothing (`SET-refused`), and a provider in use is not removed (`RES-remove`).
#[test]
fn remove_provider_is_refused_while_a_character_uses_it() {
    let mut kit = common::kit_with(settings());
    clone_scribe(&mut kit);
    let views = kit.core.handle(Event::Intent(Intent::Settings {
        op: SettingsOp::RemoveProvider {
            id: String::from("local"),
        },
    }));
    assert!(matches!(views.first(), Some(View::Failed(_))));
    assert!(
        kit.store
            .resource(Kind::Provider, "local")
            .expect("providers")
            .is_none()
    );
}

/// A character's run uses the model, system prompt, tool kit, and permissions of that
/// character (`CHAR-run`).
#[test]
fn a_run_uses_its_characters_model_prompt_and_tools() {
    let mut settings = settings();
    settings.character = String::from("Scribe");
    let mut kit = common::kit_with(settings);
    shown(
        &mut kit,
        SettingsOp::CloneCharacter {
            template: String::from("assistant"),
            id: String::from("scribe"),
            name: String::from("Scribe"),
            provider: String::from("local"),
            model: String::from("large"),
        },
    );
    kit.ready();
    kit.core.handle(Event::Intent(Intent::NewCard {
        what: String::from("write a note"),
        doer: DoerChoice::Character,
        waits_on: Vec::new(),
        request: String::from("r1"),
    }));
    let run = kit
        .host
        .records()
        .into_iter()
        .find_map(|record| match record {
            ToHost::Run {
                system,
                model,
                tools,
                ..
            } => Some((system, model, tools)),
            _ => None,
        })
        .expect("the character's run");
    assert_eq!(
        (run.1.provider.as_str(), run.1.model.as_str()),
        ("local", "large")
    );
    assert!(run.0.contains("Help the person."));
    assert!(run.2.contains(&Tool::Read));
    assert!(run.2.contains(&Tool::Write));
    assert!(!run.2.contains(&Tool::Edit));
}
