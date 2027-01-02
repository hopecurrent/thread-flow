// SPDX-License-Identifier: LicenseRef-Proprietary
//! The program's registry: the built-in provider profiles and character
//! templates, the one shared registry, and the provider test (`specs/06-resources.md`).

use crate::env_file::no_key;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_inference::Reasoning;
use thread_flow_inference::profile::{Api, EffortField, Profile, Quirks};
use thread_flow_persistence::knowledge_index::{Coverage, CoveredFolder};

/// Where the program reads a provider's key or address variable.
pub type Env = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
use std::time::{Duration, SystemTime};
use thread_flow_domain::resource::Source;
use thread_flow_ports::Store;
use thread_flow_ports::host::Model;
use thread_flow_service::resources::{
    BOOTSTRAP, CharacterTemplate, Knowledge, ProviderEffort, ProviderEffortField, ProviderProfile,
    ProviderTest, Registry,
};
use thread_flow_service::roles::Role;

/// The templates that ship with the program.
const ASSISTANT: &str = include_str!("../../../templates/characters/assistant.toml");
const CODER: &str = include_str!("../../../templates/characters/coder.toml");
const AUDITOR: &str = include_str!("../../../templates/characters/auditor.toml");
const WEAVER: &str = include_str!("../../../templates/characters/weaver.toml");

/// The built-in character templates, checked as they load.
///
/// # Errors
///
/// Words for a template that does not read or does not fit.
pub fn templates() -> Result<Vec<CharacterTemplate>, String> {
    [ASSISTANT, AUDITOR, CODER, WEAVER]
        .into_iter()
        .map(|text| {
            let template: CharacterTemplate =
                toml::from_str(text).map_err(|err| format!("a character template: {err}"))?;
            template.check()?;
            Ok(template)
        })
        .collect()
}

/// The template of the character that does the small jobs (`CHAR-job`).
const KEEPER: &str = include_str!("../../../templates/characters/keeper.toml");

/// The job character's template, checked as it loads. It is not among
/// [`templates`], so no person clones it or gives it work (`CHAR-job`).
///
/// # Errors
///
/// Words for a template that does not read or does not fit.
pub fn job_template() -> Result<CharacterTemplate, String> {
    let template: CharacterTemplate =
        toml::from_str(KEEPER).map_err(|err| format!("the job character's template: {err}"))?;
    template.check()?;
    Ok(template)
}

/// The character that does a small job: its template, the model it asks,
/// and the reasoning effort it asks for (`CHAR-job`).
#[derive(Clone, Debug)]
pub struct JobCharacter {
    /// Its prompt, purpose, and name.
    pub template: CharacterTemplate,
    /// The model a job of it asks, as `Job::new` takes it.
    pub model: Model,
    /// The effort it asks for: low.
    pub effort: Reasoning,
}

/// The job character on the model the person's characters run on, on this
/// device: the first enabled character, in name order, whose provider is
/// enabled and not hosted (`CHAR-job`). None when no character runs on this
/// device, so a job never goes to a hosted model.
///
/// # Errors
///
/// Words for a template that does not read or does not fit.
pub fn job_character(registry: &Registry) -> Result<Option<JobCharacter>, String> {
    let template = job_template()?;
    let local = registry
        .characters()
        .iter()
        .filter(|one| one.enabled)
        .filter(|one| {
            registry
                .provider(&one.provider)
                .is_some_and(|provider| provider.enabled && !provider.hosted)
        })
        .min_by(|a, b| a.name.cmp(&b.name));
    Ok(local.map(|one| JobCharacter {
        template,
        model: Model {
            provider: one.provider.clone(),
            model: one.model.clone(),
        },
        effort: Reasoning::Low,
    }))
}

/// The provider profiles the program ships, checked as they load. The typed
/// decisions profile is not a run's host, so it is not a character's provider.
///
/// # Errors
///
/// Words for a profile that does not read or does not fit.
pub fn builtin_providers() -> Result<Vec<ProviderProfile>, String> {
    let mut all = Vec::new();
    for profile in
        thread_flow_inference::profiles::all().map_err(|why| format!("a profile: {why:?}"))?
    {
        if profile.name == "openrouter-decisions" {
            continue;
        }
        let hosted = profile.name == "openrouter";
        let provider = ProviderProfile {
            id: profile.name.clone(),
            label: title(&profile.name),
            base_url: profile.base_url,
            key_env: profile.key_env,
            base_env: profile.base_env,
            models: profile.models,
            hosted,
            enabled: true,
            preferences: Default::default(),
            quirks: thread_flow_service::resources::ProviderQuirks {
                streams: profile.quirks.streams,
                temperature: profile.quirks.temperature,
                json_schema: profile.quirks.json_schema,
                preferences: profile.quirks.preferences,
                effort: profile.quirks.effort.map(provider_effort),
                effort_field: match profile.quirks.effort_field {
                    EffortField::Reasoning => ProviderEffortField::Reasoning,
                    EffortField::ReasoningEffort => ProviderEffortField::ReasoningEffort,
                },
            },
            keep_alive: profile.keep_alive,
            context_from: profile.context_from.map(|from| match from {
                thread_flow_inference::ContextFrom::OllamaLoaded => {
                    thread_flow_service::resources::ContextFrom::OllamaLoaded
                }
            }),
            last_test: None,
        };
        provider.check()?;
        all.push(provider);
    }
    Ok(all)
}

/// The id of the knowledge base over the program's own words, and of the
/// document set it covers (`KB-builtin`).
pub const OWN_WORDS: &str = thread_flow_service::look_up::OWN_WORDS;

/// The folder under the data folder the program's own words are laid out in
/// (`KB-builtin`).
pub const OWN_WORDS_FOLDER: &str = "own-words";

/// The knowledge base the program ships over its own words: lexical, over
/// the one document set [`OWN_WORDS`] (`KB-builtin`).
///
/// # Errors
///
/// Words for a base that does not fit.
pub fn own_words_base() -> Result<Knowledge, String> {
    let mut base = Knowledge::lexical(OWN_WORDS, "Thread Flow's own words", [OWN_WORDS])?;
    base.source = Source::Builtin;
    Ok(base)
}

/// Lays the program's own words out under `data` and ships the knowledge
/// base that covers them into `registry` (`KB-builtin`). Answers the folder.
///
/// # Errors
///
/// Words for a folder that cannot be laid out, or a base the registry
/// refuses.
pub fn ship_own_words(registry: &mut Registry, data: &Path) -> Result<PathBuf, String> {
    let folder = crate::own_words::lay_out(&data.join(OWN_WORDS_FOLDER))
        .map_err(|err| format!("the program's own words: {err}"))?;
    registry.ship_knowledge(own_words_base()?, &folder)?;
    Ok(folder)
}

/// Lays the design-loop weave out under `data` from the place the app reads
/// the weave from ([`crate::design_loop::place`]) and ships it into `registry`
/// (`WEAVE-builtin`): a weave the person need not add, with the five settings
/// its commands read.
///
/// # Errors
///
/// Words for a place that does not hold the weave, or a weave the registry
/// refuses.
pub fn ship_design_loop(registry: &mut Registry, data: &Path) -> Result<(), String> {
    ship_design_loop_at(registry, data, &crate::design_loop::place(data))
}

/// Lays the design-loop weave out under `data` from the place `place` — the
/// folder a person opens that holds the weave — and ships it into `registry`
/// (`WEAVE-builtin`): a weave the person need not add, with the five settings
/// its commands read.
///
/// # Errors
///
/// Words for a place that does not hold the weave, or a weave the registry
/// refuses.
pub fn ship_design_loop_at(
    registry: &mut Registry,
    data: &Path,
    place: &Path,
) -> Result<(), String> {
    let folder = crate::design_loop::lay_out(place, data)
        .map_err(|err| format!("the design-loop weave: {err}"))?;
    registry.ship_weave(crate::design_loop::body(&folder)?)
}

/// Where the knowledge index learns, at each run, the folders a base
/// covers, read from `registry` (`KB-start`). A base the program ships
/// covers its document set: the folder it was laid out in, at the revision
/// of the documents the program carries ([`crate::own_words::revision`]).
/// The revision is read once here, as the build carries one.
///
/// # Errors
///
/// When the program's own words do not read.
pub fn coverage(registry: Arc<Mutex<Registry>>) -> io::Result<impl Coverage> {
    let shipped: BTreeMap<&'static str, String> =
        BTreeMap::from([(OWN_WORDS, crate::own_words::revision()?)]);
    Ok(move |knowledge: &str| -> io::Result<Vec<CoveredFolder>> {
        let registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(base) = registry.builtin_base(knowledge) {
            return base
                .folders
                .iter()
                .map(|covered| {
                    let id = covered.folder.as_str();
                    let root = registry.document_set(id);
                    let rev = shipped.get(id);
                    match (root, rev) {
                        (Some(root), Some(rev)) => Ok(CoveredFolder {
                            folder: id.to_owned(),
                            root: root.to_path_buf(),
                            rev: rev.clone(),
                        }),
                        _ => Err(io::Error::new(
                            io::ErrorKind::NotFound,
                            format!("the program ships no document set {id}"),
                        )),
                    }
                })
                .collect();
        }
        if registry.knowledge_base(knowledge).is_some() {
            // A base over the person's folders covers nothing yet: the next
            // knowledge item reads each folder resource's root and its git
            // head as the revision.
            return Ok(Vec::new());
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no knowledge base {knowledge}"),
        ))
    })
}

/// Loads the person's registry over the program's built-ins.
///
/// # Errors
///
/// Words for a store or a record that does not read.
pub fn load(store: &dyn Store) -> Result<Registry, String> {
    Registry::load(store, builtin_providers()?, templates()?)
}

/// Seeds one default character when the registry holds none, the model names
/// a built-in provider, and the store did not seed before.
///
/// # Errors
///
/// Words for a store that refuses the seed.
pub fn seed(
    store: &mut dyn Store,
    registry: &mut Registry,
    model: Option<&Model>,
    character: &str,
    now: SystemTime,
) -> Result<bool, String> {
    let seeded = store
        .setting(BOOTSTRAP)
        .map_err(|err| format!("the bootstrap: {err}"))?
        .is_some();
    if seeded || !registry.characters().is_empty() {
        return Ok(false);
    }
    let Some(model) = model else {
        return Ok(false);
    };
    if registry.provider_source(&model.provider) != Some(Source::Builtin) {
        return Ok(false);
    }
    let id = id_for(character);
    let provider = model.provider.clone();
    let model_id = model.model.clone();
    registry.clone_character(
        store,
        "assistant",
        &id,
        character,
        &provider,
        &model_id,
        now,
    )?;
    for role in Role::ALL {
        registry.assign(store, role, character)?;
    }
    store
        .keep_setting(BOOTSTRAP, b"1")
        .map_err(|err| format!("the bootstrap: {err}"))?;
    Ok(true)
}

/// Whether a provider has the key it needs: it names no variable, or one it
/// names holds a key.
#[must_use]
pub fn keyed(profile: &ProviderProfile, env: &dyn Fn(&str) -> Option<String>) -> bool {
    profile.key_env.is_empty()
        || profile
            .key_env
            .iter()
            .any(|name| env(name).is_some_and(|key| !key.is_empty()))
}

/// Tests a provider by asking for its model list, with no completion.
///
/// # Errors
///
/// Words for a request that could not be made.
pub fn test(
    profile: &ProviderProfile,
    client: &reqwest::Client,
    runtime: &tokio::runtime::Handle,
    env: &dyn Fn(&str) -> Option<String>,
    env_file: &Path,
) -> Result<ProviderTest, String> {
    let at = humantime::format_rfc3339_seconds(SystemTime::now()).to_string();
    // Some hosts give their list of models to anybody, so an answer to a
    // request with no key would say that the provider is ready.
    if let (false, Some(name)) = (keyed(profile, env), profile.key_env.first()) {
        return Ok(ProviderTest {
            ok: false,
            text: no_key(&profile.id, name, &env_file.display().to_string()),
            at,
        });
    }
    let profile = wire_profile(profile, env);
    let url = format!("{}/models", profile.base_url.trim_end_matches('/'));
    let key = profile
        .key_env
        .iter()
        .find_map(|name| env(name).filter(|key| !key.is_empty()));
    let answer = runtime.block_on(async {
        let mut request = client
            .get(&url)
            .timeout(Duration::from_secs(10))
            .header("user-agent", "thread-flow");
        if let Some(key) = key {
            request = request.bearer_auth(key);
        }
        request.send().await
    });
    match answer {
        Ok(answer) if answer.status().is_success() => Ok(ProviderTest {
            ok: true,
            text: format!("answered with {}", answer.status().as_u16()),
            at,
        }),
        Ok(answer) => Ok(ProviderTest {
            ok: false,
            text: format!("answered with {}", answer.status().as_u16()),
            at,
        }),
        Err(err) => Ok(ProviderTest {
            ok: false,
            text: format!("could not reach {url}: {err}"),
            at,
        }),
    }
}

/// One provider as the inference crate reads it.
#[must_use]
pub fn wire_profile(profile: &ProviderProfile, env: &dyn Fn(&str) -> Option<String>) -> Profile {
    let base_url = profile
        .base_env
        .iter()
        .find_map(|name| env(name).filter(|value| !value.is_empty()))
        .unwrap_or_else(|| profile.base_url.clone());
    Profile {
        name: profile.id.clone(),
        base_url,
        api: Api::ChatCompletions,
        models: profile.models.clone(),
        key_env: profile.key_env.clone(),
        base_env: profile.base_env.clone(),
        quirks: Quirks {
            streams: profile.quirks.streams,
            temperature: profile.quirks.temperature,
            json_schema: profile.quirks.json_schema,
            preferences: profile.quirks.preferences,
            effort: profile.quirks.effort.map(wire_effort),
            effort_field: match profile.quirks.effort_field {
                ProviderEffortField::Reasoning => EffortField::Reasoning,
                ProviderEffortField::ReasoningEffort => EffortField::ReasoningEffort,
            },
        },
        keep_alive: profile.keep_alive.clone(),
        context_from: profile.context_from.map(|from| match from {
            thread_flow_service::resources::ContextFrom::OllamaLoaded => {
                thread_flow_inference::ContextFrom::OllamaLoaded
            }
        }),
    }
}

/// A wire profile's reasoning effort as the service keeps it (`INF-effort`).
fn provider_effort(effort: Reasoning) -> ProviderEffort {
    match effort {
        Reasoning::None => ProviderEffort::None,
        Reasoning::Minimal => ProviderEffort::Minimal,
        Reasoning::Low => ProviderEffort::Low,
        Reasoning::Medium => ProviderEffort::Medium,
        Reasoning::High => ProviderEffort::High,
    }
}

/// A kept profile's reasoning effort as the wire sends it (`INF-effort`).
fn wire_effort(effort: ProviderEffort) -> Reasoning {
    match effort {
        ProviderEffort::None => Reasoning::None,
        ProviderEffort::Minimal => Reasoning::Minimal,
        ProviderEffort::Low => Reasoning::Low,
        ProviderEffort::Medium => Reasoning::Medium,
        ProviderEffort::High => Reasoning::High,
    }
}

/// The id a character name makes, when it can be a resource id.
#[must_use]
pub fn id_for(name: &str) -> String {
    let mut id = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            id.push(ch.to_ascii_lowercase());
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.trim_matches('-');
    let mut id = if id.is_empty() {
        String::from("character")
    } else {
        id.to_owned()
    };
    if !id.starts_with(|ch: char| ch.is_ascii_lowercase()) {
        id.insert_str(0, "character-");
    }
    id.truncate(64);
    while id.ends_with('-') {
        id.pop();
    }
    if id.is_empty() {
        String::from("character")
    } else {
        id
    }
}

/// A built-in profile's label, in title case.
fn title(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

/// The provider test the core asks for through its probe port.
pub struct Probe {
    client: reqwest::Client,
    runtime: tokio::runtime::Handle,
    env: Env,
    env_file: PathBuf,
}

impl Probe {
    /// A probe over `client`, `runtime`, and `env`, which tells the person
    /// to write a missing key in `env_file`.
    #[must_use]
    pub fn new(
        client: reqwest::Client,
        runtime: tokio::runtime::Handle,
        env: Env,
        env_file: PathBuf,
    ) -> Probe {
        Probe {
            client,
            runtime,
            env,
            env_file,
        }
    }
}

impl thread_flow_service::probe::ProviderProbe for Probe {
    fn test(&self, profile: &ProviderProfile) -> Result<ProviderTest, String> {
        test(
            profile,
            &self.client,
            &self.runtime,
            self.env.as_ref(),
            &self.env_file,
        )
    }
}
