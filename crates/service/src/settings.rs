// SPDX-License-Identifier: LicenseRef-Proprietary
//! The Settings screen's view and operations (`specs/06-resources.md`, section
//! 2.5). The core calls this module; the registry and the store own the
//! records.

use crate::model_table::Preferences;
use crate::permissions::Permissions;
use crate::probe::ProviderProbe;
use crate::resources::{
    CharacterSpec, Folder, FolderScript, MergePolicy, ProviderProfile, ProviderQuirks, Registry,
    SettingValue, WeaveBody, WeaveRuns, WeaveSetting, WeaveTest,
};
use crate::roles::Role;
use std::time::SystemTime;
use thread_flow_domain::resource::Source;
use thread_flow_ports::host::Tool;
use thread_flow_ports::{Location, Mail, MailAccount, MailKind, Store, Weave};
use thread_flow_protocol::{
    AttentionView, CharacterInput, CharacterRow, FolderInput, FolderRow, MailboxInput, MailboxKind,
    MailboxRow, ProviderInput, ProviderRow, ProviderTestView, RoleName, RoleRow, ScriptKindName,
    ScriptView, SettingsOp, SettingsView, SourceName, TemplateRow, WeaveInput, WeaveRow,
    WeaveSettingRow, WeaveTestView,
};

/// Every provider, template, character, role, mailbox, weave, and folder as
/// one screen's snapshot (`SET-view`, `WEAVE-settings`).
#[must_use]
pub fn view(registry: &Registry, attention: AttentionView) -> SettingsView {
    SettingsView {
        providers: registry
            .providers()
            .iter()
            .map(|one| ProviderRow {
                id: one.profile.id.clone(),
                label: one.profile.label.clone(),
                base_url: one.profile.base_url.clone(),
                key_env: one.profile.key_env.clone(),
                base_env: one.profile.base_env.clone(),
                models: one.profile.models.clone(),
                hosted: one.profile.hosted,
                enabled: one.profile.enabled,
                source: match one.source {
                    Source::Builtin => SourceName::Builtin,
                    Source::User => SourceName::User,
                },
                last_test: one.profile.last_test.as_ref().map(|test| ProviderTestView {
                    ok: test.ok,
                    text: test.text.clone(),
                    at: test.at.clone(),
                }),
            })
            .collect(),
        templates: registry
            .templates()
            .iter()
            .map(|one| TemplateRow {
                id: one.id.clone(),
                version: one.version,
                name: one.name.clone(),
                capabilities: one.capabilities.clone(),
            })
            .collect(),
        characters: registry
            .characters()
            .iter()
            .map(|one| CharacterRow {
                id: one.id.clone(),
                name: one.name.clone(),
                provider: one.provider.clone(),
                model: one.model.clone(),
                prompt: one.prompt.clone(),
                capabilities: one.capabilities.clone(),
                tools: one
                    .tools
                    .iter()
                    .map(|tool| tool.name().to_owned())
                    .collect(),
                permissions: one.permissions.rows(),
                enabled: one.enabled,
                template: one.template.as_ref().map(|template| template.id.clone()),
                roles: registry
                    .roles()
                    .of(&one.name)
                    .into_iter()
                    .map(role_name)
                    .collect(),
            })
            .collect(),
        mailboxes: registry.mailboxes().iter().map(mailbox_row).collect(),
        weaves: weave_rows(registry),
        folders: registry.folders().iter().map(folder_row).collect(),
        roles: Role::ALL
            .into_iter()
            .map(|role| RoleRow {
                role: role_name(role),
                character: registry.roles().get(role).map(str::to_owned),
            })
            .collect(),
        attention,
    }
}

/// Applies one Settings operation and writes what it changes.
///
/// # Errors
///
/// Words for the first part the operation refuses.
pub fn apply(
    registry: &mut Registry,
    store: &mut dyn Store,
    probe: &dyn ProviderProbe,
    mail: &dyn Mail,
    weave: &dyn Weave,
    op: SettingsOp,
    now: SystemTime,
) -> Result<(), String> {
    match op {
        SettingsOp::AddProvider { profile } => {
            registry.add_provider(store, provider_profile(profile), now)
        }
        SettingsOp::UpdateProvider { profile } => {
            registry.update_provider(store, provider_profile(profile), now)
        }
        SettingsOp::RemoveProvider { id } => registry.remove_provider(store, &id),
        SettingsOp::TestProvider { id } => {
            let profile = registry
                .provider(&id)
                .cloned()
                .ok_or_else(|| format!("there is no provider {id}"))?;
            let test = probe.test(&profile)?;
            registry.set_test(store, &id, test, now)
        }
        SettingsOp::CloneCharacter {
            template,
            id,
            name,
            provider,
            model,
        } => registry.clone_character(store, &template, &id, &name, &provider, &model, now),
        SettingsOp::UpdateCharacter { character } => {
            let existing = registry
                .character(&character.id)
                .cloned()
                .ok_or_else(|| format!("there is no character {}", character.id))?;
            registry.update_character(store, character_spec(character, existing)?, now)
        }
        SettingsOp::RemoveCharacter { id } => registry.remove_character(store, &id),
        SettingsOp::AddMailbox { mailbox } => {
            registry.add_mailbox(store, mail_account(mailbox), now)
        }
        SettingsOp::UpdateMailbox { mailbox } => {
            registry.update_mailbox(store, mail_account(mailbox), now)
        }
        SettingsOp::RemoveMailbox { id } => registry.remove_mailbox(store, &id),
        SettingsOp::TestMailbox { id } => {
            let account = registry
                .mailbox(&id)
                .cloned()
                .ok_or_else(|| format!("there is no mailbox {id}"))?;
            let _ = mail.test(&account)?;
            Ok(())
        }
        // A weave somebody else started is asked for its weave. A weave
        // Thread Flow runs is not running yet: its file was read before this
        // operation reached here ([`crate::weaves::read_file`], `WEAVE-add`).
        SettingsOp::AddWeave { weave: input } => {
            let body = weave_body(input);
            body.check()?;
            if body.runs.is_none() {
                crate::weaves::fetch(weave, &body)?;
            }
            registry.add_weave(store, body, now)
        }
        SettingsOp::TestWeave { id } => {
            let body = registry
                .weave(&id)
                .cloned()
                .ok_or_else(|| format!("there is no weave {id}"))?;
            let test = crate::weaves::test(weave, &body, now);
            // A weave Thread Flow did not start fails its test with the
            // reason it did not start, whatever answers at its address
            // (`WEAVE-runs-fault`).
            let test = match registry.weave_fault(&id) {
                Some(fault) => WeaveTest {
                    ok: false,
                    text: fault.to_owned(),
                    at: test.at,
                },
                None => test,
            };
            registry.set_weave_test(&id, test)
        }
        // A weave is not removed while a card waits on a record in it
        // (`WEAVE-remove`): the wait would name a weave nobody can reach.
        SettingsOp::RemoveWeave { id } => {
            let board = crate::cards::load(store).map_err(|broken| broken.text)?;
            if let Some(card) =
                crate::weaves::card_waiting_in(&board.entries, &board.assignments, &id)
            {
                return Err(format!(
                    "the weave {id} is not removed while card {} waits on a record in it",
                    card.number()
                ));
            }
            // The readings kept of the weave's records go with it
            // (`WEAVE-record-kept`).
            crate::weaves::forget_weave(store, &board.entries, &id)
                .map_err(|err| format!("the readings kept of the weave {id}: {err}"))?;
            registry.remove_weave(store, &id)
        }
        SettingsOp::AddFolder { folder } => registry.add_folder(store, folder_body(folder)?, now),
        // The refusal while a card has a place in the folder (`FOLD-remove`)
        // is the core's, which holds the cards and the folder port; it makes
        // it before this operation reaches here.
        SettingsOp::RemoveFolder { id } => registry.remove_folder(store, &id),
        SettingsOp::SetFolderScripts { id, gate, scripts } => {
            let folder = registry
                .folder(&id)
                .cloned()
                .ok_or_else(|| format!("there is no folder {id}"))?;
            let changed = folder.with_scripts(gate, folder_scripts(scripts)?)?;
            registry.update_folder(store, changed, now)
        }
        SettingsOp::AssignRole { role, character } => {
            registry.assign(store, role_of(role), &character)
        }
    }
}

fn provider_profile(input: ProviderInput) -> ProviderProfile {
    ProviderProfile {
        id: input.id,
        label: input.label,
        base_url: input.base_url,
        key_env: input.key_env,
        base_env: input.base_env,
        models: input.models,
        hosted: input.hosted,
        enabled: input.enabled,
        preferences: Preferences {
            zdr: true,
            ..Preferences::default()
        },
        quirks: ProviderQuirks::default(),
        keep_alive: None,
        context_from: None,
        last_test: None,
    }
}

fn character_spec(input: CharacterInput, existing: CharacterSpec) -> Result<CharacterSpec, String> {
    let tools: Option<Vec<Tool>> = input.tools.iter().map(|name| Tool::named(name)).collect();
    let tools = tools.ok_or_else(|| String::from("a character tool is not one the core knows"))?;
    let permissions = input
        .permissions
        .iter()
        .fold(Permissions::none(), |all, row| {
            all.with(row.action, row.permission)
        });
    Ok(CharacterSpec {
        id: input.id,
        name: input.name,
        template: existing.template,
        provider: input.provider,
        model: input.model,
        prompt: input.prompt,
        capabilities: input.capabilities,
        tools,
        permissions,
        enabled: input.enabled,
    })
}

fn mailbox_row(account: &MailAccount) -> MailboxRow {
    MailboxRow {
        id: account.id.clone(),
        label: account.label.clone(),
        address: account.address.clone(),
        kind: match account.kind {
            MailKind::Maildir => MailboxKind::Maildir,
            MailKind::Imap => MailboxKind::Imap,
        },
        path: account.path.clone(),
        host: account.host.clone(),
        port: account.port,
        user: account.user.clone(),
        key_env: account.key_env.clone(),
        folder: account.folder.clone(),
        enabled: account.enabled,
    }
}

fn mail_account(input: MailboxInput) -> MailAccount {
    MailAccount {
        id: input.id,
        label: input.label,
        address: input.address,
        kind: match input.kind {
            MailboxKind::Maildir => MailKind::Maildir,
            MailboxKind::Imap => MailKind::Imap,
        },
        path: input.path,
        host: input.host,
        port: input.port,
        user: input.user,
        key_env: input.key_env,
        folder: input.folder,
        enabled: input.enabled,
    }
}

/// Every weave of the registry, with its last test and its fault: what the
/// Settings view shows the person, and what a character's `weaves` tool reads
/// (`WEAVE-settings`, `WEAVE-list-tool`).
pub(crate) fn weave_rows(registry: &Registry) -> Vec<WeaveRow> {
    registry
        .weaves()
        .iter()
        .map(|one| {
            weave_row(
                one,
                registry.weave_test(&one.id),
                registry.weave_fault(&one.id),
            )
        })
        .collect()
}

/// One weave as the Settings view holds it (`WEAVE-settings`): the name of
/// its token's variable and never the token (`WEAVE-token`).
fn weave_row(weave: &WeaveBody, last_test: Option<&WeaveTest>, fault: Option<&str>) -> WeaveRow {
    WeaveRow {
        id: weave.id.clone(),
        name: weave.name.clone(),
        address: weave.address.clone(),
        token_env: weave.token_env.clone(),
        last_test: last_test.map(|test| WeaveTestView {
            ok: test.ok,
            text: test.text.clone(),
            at: test.at.clone(),
        }),
        runs: weave
            .runs
            .as_ref()
            .map(|runs| thread_flow_protocol::WeaveRuns {
                file: runs.file.clone(),
                port: runs.port,
            }),
        fault: fault.map(str::to_owned),
        settings: weave.settings.iter().map(setting_row).collect(),
    }
}

/// One setting as the Settings view holds it: a secret by the name of its
/// variable and never its value (`WEAVE-env`).
fn setting_row(setting: &WeaveSetting) -> WeaveSettingRow {
    match &setting.value {
        SettingValue::Typed(value) => WeaveSettingRow::Typed {
            name: setting.name.clone(),
            value: value.clone(),
        },
        SettingValue::Secret(variable) => WeaveSettingRow::Secret {
            name: setting.name.clone(),
            variable: variable.clone(),
        },
        SettingValue::ModelAddress => WeaveSettingRow::ModelAddress {
            name: setting.name.clone(),
        },
        SettingValue::ModelName => WeaveSettingRow::ModelName {
            name: setting.name.clone(),
        },
    }
}

/// One setting as the person adds it (`WEAVE-env`).
fn weave_setting(row: WeaveSettingRow) -> WeaveSetting {
    match row {
        WeaveSettingRow::Typed { name, value } => WeaveSetting {
            name,
            value: SettingValue::Typed(value),
        },
        WeaveSettingRow::Secret { name, variable } => WeaveSetting {
            name,
            value: SettingValue::Secret(variable),
        },
        WeaveSettingRow::ModelAddress { name } => WeaveSetting {
            name,
            value: SettingValue::ModelAddress,
        },
        WeaveSettingRow::ModelName { name } => WeaveSetting {
            name,
            value: SettingValue::ModelName,
        },
    }
}

/// The body of a weave as the person adds it. A weave Thread Flow runs has
/// its address filled in, loopback at its port, whatever the input's address
/// says (`WEAVE-runs`).
pub(crate) fn weave_body(input: WeaveInput) -> WeaveBody {
    let runs = input.runs.map(|runs| WeaveRuns {
        file: runs.file,
        port: runs.port,
    });
    WeaveBody {
        id: input.id,
        name: input.name,
        address: runs.as_ref().map_or(input.address, WeaveRuns::address),
        token_env: input.token_env,
        source: Source::User,
        runs,
        settings: input.settings.into_iter().map(weave_setting).collect(),
    }
}

/// One folder as the Settings view holds it (`SET-view`): its location, its
/// default branch, its gate, and its place root when it has one.
fn folder_row(folder: &Folder) -> FolderRow {
    FolderRow {
        id: folder.id.clone(),
        name: folder.name.clone(),
        path: folder.location.as_path().display().to_string(),
        branch: folder.branch.clone(),
        gate: folder.gate.clone(),
        scripts: folder
            .scripts
            .iter()
            .map(|script| ScriptView {
                name: script.name.clone(),
                kind: ScriptKindName::Local,
                words: script.words.clone(),
            })
            .collect(),
        place_root: folder.places().map(|root| root.display().to_string()),
    }
}

/// The folder a person adds, checked as `FOLD-validate` has it: no remote,
/// the person's accept as the merge policy, and a day's patience.
fn folder_body(input: FolderInput) -> Result<Folder, String> {
    Folder::new(
        &input.id,
        &input.name,
        Location::local(input.path),
        None,
        &input.branch,
        input.gate,
        input.place_root.map(Location::local),
        MergePolicy::Person,
        Source::User,
    )
}

/// A folder's local scripts as a person sets them (`FOLD-scripts`). A
/// `build` script among them is refused: the folder's one build script is
/// its gate.
fn folder_scripts(views: Vec<ScriptView>) -> Result<Vec<FolderScript>, String> {
    views
        .into_iter()
        .map(|view| match view.kind {
            ScriptKindName::Local => Ok(FolderScript {
                name: view.name,
                words: view.words,
            }),
            ScriptKindName::Build => Err(format!(
                "the script {} is a build script, and a folder's one build script is its gate",
                view.name
            )),
        })
        .collect()
}

fn role_name(role: Role) -> RoleName {
    match role {
        Role::CardMaker => RoleName::CardMaker,
        Role::Doer => RoleName::Doer,
        Role::Explainer => RoleName::Explainer,
        Role::Dealer => RoleName::Dealer,
    }
}

fn role_of(role: RoleName) -> Role {
    match role {
        RoleName::CardMaker => Role::CardMaker,
        RoleName::Doer => Role::Doer,
        RoleName::Explainer => Role::Explainer,
        RoleName::Dealer => Role::Dealer,
    }
}
