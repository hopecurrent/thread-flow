// SPDX-License-Identifier: LicenseRef-Proprietary
//! Resources: provider profiles, character templates and specs, mailbox
//! accounts, weaves, the cast, and its roles (`specs/06-resources.md`). The store keeps the records; this
//! module checks them and is the one in-memory registry the core and the
//! program share.

use crate::model_table::Preferences;
use crate::permissions::Permissions;
use crate::roles::Role;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use thread_flow_domain::resource::{Kind, Resource, Source, check_id, check_name};
use thread_flow_domain::scripts::{BadScript, SCRIPTS_MOST, Script, ScriptKind, Scripts};
use thread_flow_ports::Store;
use thread_flow_ports::host::Tool;
use thread_flow_ports::knowledge::{FolderRev, IndexKind};
use thread_flow_ports::{DoerId, DoerInfo, Location, MailAccount, Slots};
use thread_flow_system::real_path;

/// The setting that keeps the role assignments.
pub const ROLES: &str = "cast-roles";

/// The setting that records the first seed ran.
pub const BOOTSTRAP: &str = "bootstrap";

/// The most models one provider profile may name.
pub const MODELS_MOST: usize = 32;

/// The longest model id.
pub const MODEL_BYTES: usize = 200;

/// The longest character prompt.
pub const PROMPT_BYTES: usize = 4_000;

/// The most capabilities one character may hold.
pub const CAPABILITIES_MOST: usize = 32;

/// The longest capability.
pub const CAPABILITY_BYTES: usize = 200;

/// The most folders one knowledge base may cover.
pub const KNOWLEDGE_FOLDERS_MOST: usize = 64;

/// The default number of lines one indexed chunk may hold.
pub const CHUNK_LINES: usize = 80;

/// The default number of bytes one indexed chunk may hold.
pub const CHUNK_BYTES: usize = 8_000;

/// The most lines one indexed chunk may hold.
pub const CHUNK_LINES_MOST: usize = 10_000;

/// The most bytes one indexed chunk may hold.
pub const CHUNK_BYTES_MOST: usize = 1_000_000;

/// The longest ignore or denial pattern.
pub const PATTERN_BYTES: usize = 1_000;

/// The most ignore or denial patterns one knowledge base may hold.
pub const PATTERNS_MOST: usize = 256;

/// The longest address a weave may answer at, in bytes (`WEAVE-validate`).
pub const WEAVE_ADDRESS_BYTES: usize = 2_048;

/// The longest path of a weave's file, in bytes (`WEAVE-validate`).
pub const WEAVE_FILE_BYTES: usize = 4_096;

/// How the name of a weave's file ends (`WEAVE-validate`).
pub const WEAVE_FILE_END: &str = ".stol.json";

/// The most settings one weave may hold (`WEAVE-validate`).
pub const WEAVE_SETTINGS_MOST: usize = 64;

/// The longest value a person may type for a weave's setting, in bytes
/// (`WEAVE-validate`).
pub const WEAVE_SETTING_BYTES: usize = 4_096;

/// The host every weave Thread Flow runs answers at: loopback
/// (`WEAVE-runs`).
pub const WEAVE_LOOPBACK: &str = "127.0.0.1";

/// The names a knowledge base always leaves out, beside its own denial list.
/// The list is data, and a base starts with these names so keys and environment
/// files stay out of a new base.
pub const DEFAULT_DENY: [&str; 8] = [
    ".env",
    "*.env",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "id_rsa",
    "id_ed25519",
];

/// One model host as the person allows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderProfile {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub label: String,
    /// Where the host is.
    pub base_url: String,
    /// The environment variables a key may come from, in order.
    #[serde(default)]
    pub key_env: Vec<String>,
    /// The environment variables its address may come from, in order.
    #[serde(default)]
    pub base_env: Vec<String>,
    /// The model ids it serves, or none for any.
    #[serde(default)]
    pub models: Vec<String>,
    /// Whether it is a hosted provider.
    pub hosted: bool,
    /// Whether the person allows it.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// What a request carries, and where it may go.
    #[serde(default = "zdr_preferences")]
    pub preferences: Preferences,
    /// What the host states about itself.
    #[serde(default)]
    pub quirks: ProviderQuirks,
    /// How long a host on the device keeps a model loaded after a call, in
    /// the host's own words for a time; none leaves the host's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<String>,
    /// Where a host on the device says how many tokens its model reads as it
    /// runs, when it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_from: Option<ContextFrom>,
    /// The result of its last test, or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_test: Option<ProviderTest>,
}

/// Where a host on the device says how many tokens a model reads as it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContextFrom {
    /// Ollama's `/api/ps`, which names a loaded model's context.
    OllamaLoaded,
}

/// The differences a host states.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderQuirks {
    /// Whether the host streams an answer.
    pub streams: bool,
    /// Whether the host takes a temperature.
    pub temperature: bool,
    /// Whether the host takes a JSON schema.
    pub json_schema: bool,
    /// Whether the host takes the serving preferences.
    pub preferences: bool,
    /// The reasoning effort sent for a call that states none; none sends
    /// nothing, and the host's own default holds (`INF-effort`). A profile
    /// kept before this field reads as none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<ProviderEffort>,
    /// The field the host takes a reasoning effort in.
    pub effort_field: ProviderEffortField,
}

/// How much a model reasons before it answers, as a profile states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderEffort {
    /// No reasoning.
    None,
    /// The least reasoning.
    Minimal,
    /// A little reasoning.
    Low,
    /// Some reasoning.
    Medium,
    /// Much reasoning.
    High,
}

/// The field a host takes a reasoning effort in (`INF-effort`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderEffortField {
    /// OpenRouter's `reasoning` object.
    #[default]
    Reasoning,
    /// The `reasoning_effort` field of the OpenAI OpenAPI document.
    ReasoningEffort,
}

/// What one provider test found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderTest {
    /// Whether the host answered.
    pub ok: bool,
    /// What a person reads about it.
    pub text: String,
    /// When it ran, as RFC 3339.
    pub at: String,
}

/// One provider profile with where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct RegistryProvider {
    /// The profile.
    pub profile: ProviderProfile,
    /// Built in or the person's.
    pub source: Source,
}

impl ProviderProfile {
    /// The profile as JSON for the store.
    ///
    /// # Errors
    ///
    /// Words for a profile the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("a provider profile as JSON: {err}"))
    }

    /// The profile a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not a provider profile, or a profile that does
    /// not fit.
    pub fn from_json(text: &str) -> Result<ProviderProfile, String> {
        let profile: ProviderProfile = serde_json::from_str(text)
            .map_err(|err| format!("a provider profile's JSON: {err}"))?;
        profile.check()?;
        Ok(profile)
    }

    /// Whether the profile fits `PROV-validate`.
    ///
    /// # Errors
    ///
    /// One sentence for the first part that does not.
    pub fn check(&self) -> Result<(), String> {
        check_id(&self.id).map_err(|err| err.to_string())?;
        check_name(&self.label).map_err(|err| err.to_string())?;
        if !(self.base_url.starts_with("http://") || self.base_url.starts_with("https://")) {
            return Err(String::from(
                "a provider's base URL is not http:// or https://",
            ));
        }
        for name in self.key_env.iter().chain(&self.base_env) {
            if !env_name(name) {
                return Err(format!(
                    "the environment variable {name:?} is not uppercase letters, digits, and _"
                ));
            }
        }
        if self.models.len() > MODELS_MOST {
            return Err(format!("a provider names more than {MODELS_MOST} models"));
        }
        if let Some(model) = self.models.iter().find(|model| {
            model.trim().is_empty()
                || model.len() > MODEL_BYTES
                || model.chars().any(char::is_control)
        }) {
            return Err(format!(
                "the model {model:?} is empty, too long, or holds a control character"
            ));
        }
        Ok(())
    }

    /// The base URL without a final slash, so `/models` joins cleanly.
    #[must_use]
    pub fn base(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }
}

/// A built-in character definition a person may clone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CharacterTemplate {
    /// Its stable id.
    pub id: String,
    /// Its version, from 1.
    pub version: u32,
    /// The name a person reads.
    pub name: String,
    /// The system prompt for the character.
    pub prompt: String,
    /// What it can do.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// The tools its runs may use.
    #[serde(default)]
    pub tools: Vec<Tool>,
    /// The permissions its runs start with.
    #[serde(default)]
    pub permissions: Permissions,
}

impl CharacterTemplate {
    /// Whether the template fits `CHAR-template`.
    ///
    /// # Errors
    ///
    /// One sentence for the first part that does not.
    pub fn check(&self) -> Result<(), String> {
        check_id(&self.id).map_err(|err| err.to_string())?;
        check_name(&self.name).map_err(|err| err.to_string())?;
        if self.version == 0 {
            return Err(String::from("a character template's version is 0"));
        }
        check_prompt(&self.prompt)?;
        check_capabilities(&self.capabilities)?;
        check_tools(&self.tools)?;
        Ok(())
    }
}

/// The template a clone came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateRef {
    /// The template id.
    pub id: String,
    /// The template version.
    pub version: u32,
}

/// One character the person owns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CharacterSpec {
    /// Its stable id.
    pub id: String,
    /// The name a person reads and a card's doer carries.
    pub name: String,
    /// The template it came from, when it is a clone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<TemplateRef>,
    /// The provider profile it uses.
    pub provider: String,
    /// The model it uses.
    pub model: String,
    /// The system prompt for its runs.
    pub prompt: String,
    /// What it can do.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// The tools its runs may use.
    #[serde(default)]
    pub tools: Vec<Tool>,
    /// The permissions its runs start with.
    #[serde(default)]
    pub permissions: Permissions,
    /// Whether the person allows it to run.
    #[serde(default = "yes")]
    pub enabled: bool,
}

impl CharacterSpec {
    /// A character cloned from `template`.
    #[must_use]
    pub fn from_template(
        template: &CharacterTemplate,
        id: &str,
        name: &str,
        provider: &str,
        model: &str,
    ) -> CharacterSpec {
        CharacterSpec {
            id: id.to_owned(),
            name: name.to_owned(),
            template: Some(TemplateRef {
                id: template.id.clone(),
                version: template.version,
            }),
            provider: provider.to_owned(),
            model: model.to_owned(),
            prompt: template.prompt.clone(),
            capabilities: template.capabilities.clone(),
            tools: template.tools.clone(),
            permissions: template.permissions.clone(),
            enabled: true,
        }
    }

    /// The spec as JSON for the store.
    ///
    /// # Errors
    ///
    /// Words for a spec the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("a character as JSON: {err}"))
    }

    /// The character a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not a character, or a character that does not
    /// fit.
    pub fn from_json(text: &str) -> Result<CharacterSpec, String> {
        let character: CharacterSpec =
            serde_json::from_str(text).map_err(|err| format!("a character's JSON: {err}"))?;
        character.check()?;
        Ok(character)
    }

    /// Whether the spec fits `CHAR-spec`.
    ///
    /// # Errors
    ///
    /// One sentence for the first part that does not.
    pub fn check(&self) -> Result<(), String> {
        check_id(&self.id).map_err(|err| err.to_string())?;
        check_name(&self.name).map_err(|err| err.to_string())?;
        check_id(&self.provider).map_err(|err| format!("the provider: {err}"))?;
        if self.model.trim().is_empty()
            || self.model.len() > MODEL_BYTES
            || self.model.chars().any(char::is_control)
        {
            return Err(String::from(
                "a character's model is empty, too long, or holds a control character",
            ));
        }
        check_prompt(&self.prompt)?;
        check_capabilities(&self.capabilities)?;
        check_tools(&self.tools)?;
        if let Some(template) = &self.template {
            check_id(&template.id).map_err(|err| format!("the template: {err}"))?;
            if template.version == 0 {
                return Err(String::from("a character's template version is 0"));
            }
        }
        Ok(())
    }

    /// The doer this character offers, free when a slot is.
    #[must_use]
    pub fn doer(&self, slots: Slots) -> DoerInfo {
        DoerInfo {
            who: DoerId::Character {
                name: self.name.clone(),
                model: self.model.clone(),
            },
            capabilities: self.capabilities.clone(),
            meets_every_need: false,
            free_now: slots.has_room(),
            cost: 0.0,
        }
    }
}

/// Which character fills each role.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleAssignments {
    /// The card maker's character, when one is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_maker: Option<String>,
    /// The doer's character, when one is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doer: Option<String>,
    /// The explainer's character, when one is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explainer: Option<String>,
    /// The dealer's character, when one is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dealer: Option<String>,
}

impl RoleAssignments {
    /// The character a role names.
    #[must_use]
    pub fn get(&self, role: Role) -> Option<&str> {
        match role {
            Role::CardMaker => self.card_maker.as_deref(),
            Role::Doer => self.doer.as_deref(),
            Role::Explainer => self.explainer.as_deref(),
            Role::Dealer => self.dealer.as_deref(),
        }
    }

    /// Puts `character` in `role`, or takes the role away with none.
    pub fn set(&mut self, role: Role, character: Option<String>) {
        match role {
            Role::CardMaker => self.card_maker = character,
            Role::Doer => self.doer = character,
            Role::Explainer => self.explainer = character,
            Role::Dealer => self.dealer = character,
        }
    }

    /// The roles `character` fills.
    #[must_use]
    pub fn of(&self, character: &str) -> Vec<Role> {
        Role::ALL
            .into_iter()
            .filter(|role| self.get(*role) == Some(character))
            .collect()
    }

    /// The assignments as JSON for the store.
    ///
    /// # Errors
    ///
    /// Words for assignments the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("the roles as JSON: {err}"))
    }

    /// The assignments a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not role assignments.
    pub fn from_json(text: &str) -> Result<RoleAssignments, String> {
        serde_json::from_str(text).map_err(|err| format!("the stored roles: {err}"))
    }
}

/// How a folder's work lands on its own branch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MergePolicy {
    /// The person accepts the work, then it lands.
    #[default]
    Person,
    /// The folder's gate accepts the work, then it lands.
    Gate,
}

/// The merge policy under the name a caller may use for it.
pub type Merge = MergePolicy;

/// One working folder, repository, or document set (`FOLD-body`).
///
/// The folder's own location is a [`Location`], because the folder's place
/// root may later be somewhere other than this device. The gate is the words
/// of a `build` script: the check that a run must pass before its work may
/// land.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The folder's own location.
    pub location: Location,
    /// The remote it pushes to, when it has one.
    #[serde(
        default,
        alias = "url",
        alias = "remote_url",
        skip_serializing_if = "Option::is_none"
    )]
    pub remote: Option<String>,
    /// The folder's default branch.
    #[serde(default, alias = "default_branch")]
    pub branch: String,
    /// The gate's words: a `build` script's command line.
    #[serde(default, deserialize_with = "gate_words")]
    pub gate: Vec<String>,
    /// The folder's local scripts, which a run in one of its card's places
    /// may start by name (`FOLD-scripts`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<FolderScript>,
    /// Where this folder's card places live; none means it cannot host a
    /// change.
    #[serde(
        default,
        alias = "place",
        alias = "places",
        alias = "root",
        skip_serializing_if = "Option::is_none"
    )]
    pub place_root: Option<Location>,
    /// What accepts the work before it lands.
    #[serde(default, alias = "merge_policy")]
    pub merge: MergePolicy,
    /// How long a card in this folder may wait before the person is told it
    /// is stuck (`ATTN-stuck`). A day when the folder names none.
    #[serde(
        default = "default_patience",
        alias = "patience_seconds",
        deserialize_with = "patience_seconds",
        serialize_with = "as_patience_seconds"
    )]
    pub patience: Duration,
    /// Where the folder came from.
    #[serde(default = "user_source")]
    pub source: Source,
}

/// One of a folder's local scripts: a name and a command line, as
/// `TASK-scripts` bounds them (`FOLD-scripts`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderScript {
    /// The name a run starts it by.
    pub name: String,
    /// The program, then its arguments.
    pub words: Vec<String>,
}

/// The name the gate holds among a folder's scripts.
pub const GATE_NAME: &str = "gate";

/// How long a folder's card may wait when the folder names nothing.
pub fn default_patience() -> Duration {
    crate::attention::PATIENCE_DEFAULT
}

fn patience_seconds<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let seconds = u64::deserialize(deserializer)?;
    Ok(Duration::from_secs(seconds))
}

fn as_patience_seconds<S>(patience: &Duration, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    serializer.serialize_u64(patience.as_secs())
}

fn user_source() -> Source {
    Source::User
}

fn gate_words<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Gate {
        Words(Vec<String>),
        Line(String),
    }
    Ok(match Gate::deserialize(deserializer)? {
        Gate::Words(words) => words,
        Gate::Line(line) => line.split_whitespace().map(str::to_owned).collect(),
    })
}

impl Folder {
    /// A folder with every field named.
    ///
    /// # Errors
    ///
    /// [`Folder::check`]'s words for the first part that does not fit.
    #[allow(
        clippy::too_many_arguments,
        reason = "a folder's body is the set of fields a person sets; naming them once is clearer than a builder for eight values"
    )]
    pub fn new(
        id: &str,
        name: &str,
        location: Location,
        remote: Option<String>,
        branch: &str,
        gate: Vec<String>,
        place_root: Option<Location>,
        merge: MergePolicy,
        source: Source,
    ) -> Result<Folder, String> {
        let folder = Folder {
            id: id.to_owned(),
            name: name.to_owned(),
            location,
            remote,
            branch: branch.to_owned(),
            gate,
            scripts: Vec::new(),
            place_root,
            merge,
            patience: default_patience(),
            source,
        };
        folder.check()?;
        Ok(folder)
    }

    /// The folder as JSON for the store.
    ///
    /// # Errors
    ///
    /// Words for a folder the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("a folder as JSON: {err}"))
    }

    /// The folder a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not a folder, or a folder that does not fit.
    pub fn from_json(text: &str) -> Result<Folder, String> {
        let folder: Folder =
            serde_json::from_str(text).map_err(|err| format!("a folder's JSON: {err}"))?;
        folder.check()?;
        Ok(folder)
    }

    /// Whether the folder fits `FOLD-validate`.
    ///
    /// # Errors
    ///
    /// One sentence for the first part that does not.
    pub fn check(&self) -> Result<(), String> {
        check_id(&self.id).map_err(|err| err.to_string())?;
        check_name(&self.name).map_err(|err| err.to_string())?;
        let Some(location) = self.location.path() else {
            return Err(String::from(
                "a folder's own location is not a path on this device",
            ));
        };
        if !location.is_dir() {
            return Err(format!(
                "the folder's location {} is not a folder that exists",
                location.display()
            ));
        }
        if self.branch.trim().is_empty()
            || self.branch.len() > 255
            || self.branch.chars().any(char::is_control)
        {
            return Err(String::from(
                "a folder's default branch is empty, too long, or holds a control character",
            ));
        }
        if self.remote.is_some() && self.branch.trim().is_empty() {
            return Err(String::from("a folder with a remote has no default branch"));
        }
        if let Some(remote) = &self.remote
            && (remote.trim().is_empty() || remote.chars().any(char::is_control))
        {
            return Err(String::from(
                "a folder's remote is empty or holds a control character",
            ));
        }
        if self.gate.is_empty() {
            return Err(String::from(
                "the folder names no gate. Write the command that must pass before a card's work \
                 can be accepted, such as the one that runs its tests",
            ));
        }
        let gate = Script::new(GATE_NAME, ScriptKind::Build, self.gate.clone())
            .map_err(|err| format!("the gate words: {err}"))?;
        self.checked_scripts(gate)?;
        if let Some(root) = &self.place_root {
            let Some(root) = root.path() else {
                return Err(String::from(
                    "a folder's place root is not a path on this device",
                ));
            };
            check_place_root(location, root)?;
        }
        Ok(())
    }
}

impl Folder {
    /// The folder's scripts as `TASK-scripts` holds a list: the gate, its
    /// one `build` script, then each local script (`FOLD-scripts`).
    fn checked_scripts(&self, gate: Script) -> Result<Scripts, String> {
        let mut all = vec![gate];
        for script in &self.scripts {
            all.push(
                Script::new(&script.name, ScriptKind::Local, script.words.clone())
                    .map_err(|err| format!("the folder's script {}: {err}", script.name))?,
            );
        }
        Scripts::new(all).map_err(|err| match err {
            BadScript::TooMany => {
                format!("a folder holds at most {SCRIPTS_MOST} scripts with its gate")
            }
            other => format!("the folder's scripts: {other}"),
        })
    }

    /// The same folder with another gate and other local scripts, when they
    /// fit (`FOLD-scripts`).
    ///
    /// # Errors
    ///
    /// [`Folder::check`]'s words for the first part that does not fit.
    pub fn with_scripts(
        mut self,
        gate: Vec<String>,
        scripts: Vec<FolderScript>,
    ) -> Result<Folder, String> {
        self.gate = gate;
        self.scripts = scripts;
        self.check()?;
        Ok(self)
    }
}

static PROBE: AtomicU64 = AtomicU64::new(0);

/// Whether `root` can hold this folder's places: it is writable, and it is
/// not inside the folder itself.
fn check_place_root(folder: &Path, root: &Path) -> Result<(), String> {
    fs::create_dir_all(root)
        .map_err(|err| format!("the place root {} cannot be made: {err}", root.display()))?;
    if !root.is_dir() {
        return Err(format!("the place root {} is not a folder", root.display()));
    }
    // Both made real by the system part, in one form, so one is inside the
    // other only when it is (`design/seams/system.md`, "A path made real").
    let folder = real_path(folder).map_err(|err| {
        format!(
            "the folder's location {} cannot be read: {err}",
            folder.display()
        )
    })?;
    let root = real_path(root)
        .map_err(|err| format!("the place root {} cannot be read: {err}", root.display()))?;
    if root.starts_with(&folder) {
        return Err(format!(
            "the place root {} is inside the folder {}",
            root.display(),
            folder.display()
        ));
    }
    let probe = root.join(format!(
        ".thread-flow-write-{}-{}",
        std::process::id(),
        PROBE.fetch_add(1, Ordering::Relaxed)
    ));
    let made = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&probe);
    match made {
        Ok(mut file) => {
            file.write_all(b"thread-flow").map_err(|err| {
                format!("the place root {} cannot be written: {err}", root.display())
            })?;
            fs::remove_file(&probe).map_err(|err| {
                format!("the place root {} cannot be cleaned: {err}", root.display())
            })?;
            Ok(())
        }
        Err(err) => Err(format!(
            "the place root {} cannot be written: {err}",
            root.display()
        )),
    }
}

/// The place root a folder's card uses, when the folder can host a place.
#[must_use]
pub fn place_root_of(folder: &Folder) -> Option<&Path> {
    folder.place_root.as_ref().and_then(Location::path)
}

impl std::ops::Deref for Folder {
    type Target = str;

    /// A folder's id, so a caller that names a folder may give the body.
    fn deref(&self) -> &str {
        &self.id
    }
}

impl AsRef<str> for Folder {
    fn as_ref(&self) -> &str {
        &self.id
    }
}

impl Folder {
    /// The folder's own location, when it is a path on this device.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.location.path()
    }

    /// The place root, when the folder can host a place.
    #[must_use]
    pub fn places(&self) -> Option<&Path> {
        place_root_of(self)
    }

    /// The folder's default branch.
    #[must_use]
    pub fn default_branch(&self) -> &str {
        &self.branch
    }

    /// The folder's merge policy.
    #[must_use]
    pub fn merge_policy(&self) -> MergePolicy {
        self.merge
    }

    /// How long a card in this folder may wait before it is stuck.
    #[must_use]
    pub fn patience(&self) -> Duration {
        self.patience
    }

    /// The same folder with another patience, for a person or a test that
    /// wants a wait to come back sooner.
    #[must_use]
    pub fn with_patience(mut self, patience: Duration) -> Folder {
        self.patience = patience;
        self
    }
}

/// One folder a knowledge base covers, with the revision its index stands on
/// when the base was last built.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KnowledgeFolder {
    /// The folder resource's id.
    pub folder: String,
    /// The revision the folder's index was built from, or empty when it has
    /// not been indexed yet.
    #[serde(default)]
    pub rev: String,
}

impl<'de> Deserialize<'de> for KnowledgeFolder {
    fn deserialize<D>(deserializer: D) -> Result<KnowledgeFolder, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum One {
            Name(String),
            Row {
                #[serde(alias = "id", alias = "name")]
                folder: String,
                #[serde(default)]
                rev: String,
            },
        }
        Ok(match One::deserialize(deserializer)? {
            One::Name(folder) => KnowledgeFolder {
                folder,
                rev: String::new(),
            },
            One::Row { folder, rev } => KnowledgeFolder { folder, rev },
        })
    }
}

impl From<&str> for KnowledgeFolder {
    fn from(folder: &str) -> KnowledgeFolder {
        KnowledgeFolder {
            folder: folder.to_owned(),
            rev: String::new(),
        }
    }
}

impl From<String> for KnowledgeFolder {
    fn from(folder: String) -> KnowledgeFolder {
        KnowledgeFolder {
            folder,
            rev: String::new(),
        }
    }
}

fn default_chunk_lines() -> usize {
    CHUNK_LINES
}

fn default_chunk_bytes() -> usize {
    CHUNK_BYTES
}

fn default_deny() -> Vec<String> {
    DEFAULT_DENY.iter().map(|one| (*one).to_owned()).collect()
}

/// A knowledge base: an indexed, rebuildable view over a folder or several
/// (`specs/10-knowledge.md`, `KB-body`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Knowledge {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The folders it covers.
    #[serde(default)]
    pub folders: Vec<KnowledgeFolder>,
    /// How the index finds a query.
    #[serde(default, alias = "index_kind", alias = "kind")]
    pub index: IndexKind,
    /// Patterns of files the base leaves out; a folder's own ignore rules
    /// still apply.
    #[serde(default, alias = "ignored")]
    pub ignore: Vec<String>,
    /// Patterns of files the base may never index.
    #[serde(default = "default_deny", alias = "deny_list", alias = "denied")]
    pub deny: Vec<String>,
    /// The most lines one indexed chunk may hold.
    #[serde(default = "default_chunk_lines")]
    pub chunk_lines: usize,
    /// The most bytes one indexed chunk may hold.
    #[serde(default = "default_chunk_bytes")]
    pub chunk_bytes: usize,
    /// Where the base came from.
    #[serde(default = "user_source")]
    pub source: Source,
}

impl Default for Knowledge {
    fn default() -> Knowledge {
        Knowledge {
            id: String::new(),
            name: String::new(),
            folders: Vec::new(),
            index: IndexKind::Lexical,
            ignore: Vec::new(),
            deny: default_deny(),
            chunk_lines: default_chunk_lines(),
            chunk_bytes: default_chunk_bytes(),
            source: Source::User,
        }
    }
}

impl Knowledge {
    /// A lexical knowledge base over `folders`, with the default denial list
    /// and chunk bounds.
    ///
    /// # Errors
    ///
    /// [`Knowledge::check`]'s words for the first part that does not fit.
    pub fn lexical(
        id: &str,
        name: &str,
        folders: impl IntoIterator<Item = impl Into<KnowledgeFolder>>,
    ) -> Result<Knowledge, String> {
        let knowledge = Knowledge {
            id: id.to_owned(),
            name: name.to_owned(),
            folders: folders.into_iter().map(Into::into).collect(),
            ..Knowledge::default()
        };
        knowledge.check()?;
        Ok(knowledge)
    }

    /// A knowledge base with every field named.
    ///
    /// # Errors
    ///
    /// [`Knowledge::check`]'s words for the first part that does not fit.
    #[allow(
        clippy::too_many_arguments,
        reason = "a knowledge base's body is the set of fields a person sets; naming them once is clearer than a builder for nine values"
    )]
    pub fn new(
        id: &str,
        name: &str,
        folders: Vec<KnowledgeFolder>,
        index: IndexKind,
        ignore: Vec<String>,
        deny: Vec<String>,
        chunk_lines: usize,
        chunk_bytes: usize,
        source: Source,
    ) -> Result<Knowledge, String> {
        let knowledge = Knowledge {
            id: id.to_owned(),
            name: name.to_owned(),
            folders,
            index,
            ignore,
            deny,
            chunk_lines,
            chunk_bytes,
            source,
        };
        knowledge.check()?;
        Ok(knowledge)
    }

    /// The base as JSON for the store.
    ///
    /// # Errors
    ///
    /// Words for a base the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("a knowledge base as JSON: {err}"))
    }

    /// The base a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not a knowledge base, or one that does not fit.
    pub fn from_json(text: &str) -> Result<Knowledge, String> {
        let knowledge: Knowledge =
            serde_json::from_str(text).map_err(|err| format!("a knowledge base's JSON: {err}"))?;
        knowledge.check()?;
        Ok(knowledge)
    }

    /// Whether the base fits `KB-body`.
    ///
    /// # Errors
    ///
    /// One sentence for the first part that does not.
    pub fn check(&self) -> Result<(), String> {
        check_id(&self.id).map_err(|err| err.to_string())?;
        check_name(&self.name).map_err(|err| err.to_string())?;
        if self.folders.is_empty() {
            return Err(String::from("a knowledge base covers no folder"));
        }
        if self.folders.len() > KNOWLEDGE_FOLDERS_MOST {
            return Err(format!(
                "a knowledge base covers more than {KNOWLEDGE_FOLDERS_MOST} folders"
            ));
        }
        let mut seen = Vec::new();
        for folder in &self.folders {
            check_id(&folder.folder).map_err(|err| format!("the folder: {err}"))?;
            if seen.contains(&folder.folder) {
                return Err(format!(
                    "the knowledge base covers the folder {} twice",
                    folder.folder
                ));
            }
            if folder.rev.chars().any(char::is_control) {
                return Err(format!(
                    "the revision for the folder {} holds a control character",
                    folder.folder
                ));
            }
            seen.push(folder.folder.clone());
        }
        check_patterns("ignore", &self.ignore)?;
        check_patterns("deny", &self.deny)?;
        if self.chunk_lines == 0 || self.chunk_lines > CHUNK_LINES_MOST {
            return Err(format!(
                "a knowledge base's chunk holds 0 or more than {CHUNK_LINES_MOST} lines"
            ));
        }
        if self.chunk_bytes == 0 || self.chunk_bytes > CHUNK_BYTES_MOST {
            return Err(format!(
                "a knowledge base's chunk holds 0 or more than {CHUNK_BYTES_MOST} bytes"
            ));
        }
        Ok(())
    }

    /// The folders the base covers, by id.
    #[must_use]
    pub fn covers(&self, folder: &str) -> bool {
        self.folders.iter().any(|one| one.folder == folder)
    }

    /// The indexed revision the body holds for `folder`, when it holds one.
    #[must_use]
    pub fn indexed_rev(&self, folder: &str) -> Option<&str> {
        self.folders
            .iter()
            .find(|one| one.folder == folder)
            .map(|one| one.rev.as_str())
            .filter(|rev| !rev.is_empty())
    }
}

fn check_patterns(which: &str, patterns: &[String]) -> Result<(), String> {
    if patterns.len() > PATTERNS_MOST {
        return Err(format!(
            "a knowledge base's {which} list holds more than {PATTERNS_MOST} patterns"
        ));
    }
    if let Some(pattern) = patterns.iter().find(|one| {
        one.trim().is_empty() || one.len() > PATTERN_BYTES || one.chars().any(char::is_control)
    }) {
        return Err(format!(
            "the {which} pattern {pattern:?} is empty, too long, or holds a control character"
        ));
    }
    for pattern in patterns {
        crate::search::glob(pattern).map_err(|err| format!("the {which} pattern: {err}"))?;
    }
    Ok(())
}

/// That Thread Flow runs a weave itself (`WEAVE-runs`): the weave's file on
/// this device, and the port the running weave answers at on loopback.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaveRuns {
    /// The weave's file: an absolute path to a `.stol.json` file.
    pub file: String,
    /// The port, 1 to 65535.
    pub port: u16,
}

impl WeaveRuns {
    /// The address a weave Thread Flow runs answers at: loopback at its
    /// port. It is derived and never typed (`WEAVE-runs`).
    #[must_use]
    pub fn address(&self) -> String {
        format!("http://{WEAVE_LOOPBACK}:{}", self.port)
    }

    /// Whether the part fits `WEAVE-validate`.
    fn check(&self) -> Result<(), String> {
        if self.file.len() > WEAVE_FILE_BYTES {
            return Err(format!(
                "a weave's file is a path of over {WEAVE_FILE_BYTES} bytes"
            ));
        }
        if self.file.chars().any(char::is_control) {
            return Err(String::from("a weave's file holds a control character"));
        }
        if !std::path::Path::new(&self.file).is_absolute() {
            return Err(String::from(
                "a weave's file is not an absolute path on this device",
            ));
        }
        if !self.file.ends_with(WEAVE_FILE_END) {
            return Err(format!("a weave's file does not end in {WEAVE_FILE_END}"));
        }
        if self.port == 0 {
            return Err(String::from("a weave's port is 1 to 65535, never 0"));
        }
        Ok(())
    }
}

/// Where the value of a weave's setting comes from (`WEAVE-env`).
///
/// It is data, a kind of value, and names no weave: a kind the program
/// fills in by itself is one more variant here, with no value in the body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SettingValue {
    /// Text the person typed, kept in the body as it is.
    Typed(String),
    /// A secret: the name of the variable that holds it in the store a
    /// provider's key is read from (`PROG-env-file`). The body holds the
    /// name and never the value (`WEAVE-token`).
    Secret(String),
    /// The address of the model this app uses, which the program fills in
    /// when it starts the weave, and only for a model on this device
    /// (`WEAVE-start-env`). Kept as the word `model_address`.
    ModelAddress,
    /// The name of the model this app uses, which the program fills in
    /// when it starts the weave, and only for a model on this device
    /// (`WEAVE-start-env`). Kept as the word `model_name`.
    ModelName,
}

/// One setting of a weave: a name in its process's environment, and where
/// its value comes from (`WEAVE-env`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaveSetting {
    /// The variable's name in the process's environment.
    pub name: String,
    /// Where its value comes from.
    pub value: SettingValue,
}

impl WeaveSetting {
    /// A setting whose value the person typed.
    #[must_use]
    pub fn typed(name: &str, value: &str) -> WeaveSetting {
        WeaveSetting {
            name: name.to_owned(),
            value: SettingValue::Typed(value.to_owned()),
        }
    }

    /// A setting whose value is the secret under the variable `from`.
    #[must_use]
    pub fn secret(name: &str, from: &str) -> WeaveSetting {
        WeaveSetting {
            name: name.to_owned(),
            value: SettingValue::Secret(from.to_owned()),
        }
    }

    /// Whether the program fills the value with the model this app uses.
    #[must_use]
    pub fn takes_the_model(&self) -> bool {
        matches!(
            self.value,
            SettingValue::ModelAddress | SettingValue::ModelName
        )
    }

    /// Whether the setting fits `WEAVE-validate`.
    fn check(&self) -> Result<(), String> {
        if !env_name(&self.name) {
            return Err(format!(
                "the setting {:?} is not named by 1 to 128 uppercase letters, digits, and _",
                self.name
            ));
        }
        match &self.value {
            SettingValue::Typed(value) if value.len() > WEAVE_SETTING_BYTES => Err(format!(
                "the setting {} is over {WEAVE_SETTING_BYTES} bytes",
                self.name
            )),
            SettingValue::Typed(value) if value.chars().any(char::is_control) => Err(format!(
                "the setting {} holds a control character",
                self.name
            )),
            SettingValue::Secret(from) if !env_name(from) => Err(format!(
                "the setting {} names the secret {from:?}, which is not 1 to 128 \
                 uppercase letters, digits, and _",
                self.name
            )),
            SettingValue::Typed(_)
            | SettingValue::Secret(_)
            | SettingValue::ModelAddress
            | SettingValue::ModelName => Ok(()),
        }
    }
}

/// One weave running, as the registry keeps it (`specs/11-weaves.md`,
/// `WEAVE-body`): its id, its name, its address, its token variable, its
/// source, when Thread Flow runs it its file and its port, and its
/// settings, and nothing else.
///
/// The body names the environment variable that holds the token and never
/// holds the token (`WEAVE-token`), as a mailbox names its key's variable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaveBody {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The `http` or `https` URL the running weave answers at.
    pub address: String,
    /// The environment variable that holds the token; none for a running
    /// weave that asks no token.
    pub token_env: Option<String>,
    /// Where the weave came from: always the person.
    pub source: Source,
    /// That Thread Flow runs the weave, and how; none for a weave somebody
    /// else started (`WEAVE-runs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs: Option<WeaveRuns>,
    /// The settings its process is given, in the person's order
    /// (`WEAVE-env`); none for a body kept before there were settings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<WeaveSetting>,
}

/// The result of a weave's last test (`WEAVE-settings`). The registry holds
/// it in memory and in no resource, because a test changes no resource
/// (`WEAVE-test`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeaveTest {
    /// Whether the running weave answered.
    pub ok: bool,
    /// What the test said.
    pub text: String,
    /// When it ran.
    pub at: String,
}

impl WeaveBody {
    /// The weave as JSON for the store.
    ///
    /// # Errors
    ///
    /// Words for a weave the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("a weave as JSON: {err}"))
    }

    /// The weave a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not a weave's body, or a weave that does not
    /// fit.
    pub fn from_json(text: &str) -> Result<WeaveBody, String> {
        let weave: WeaveBody =
            serde_json::from_str(text).map_err(|err| format!("a weave's JSON: {err}"))?;
        weave.check()?;
        Ok(weave)
    }

    /// Whether the weave fits `WEAVE-validate` and `WEAVE-kind`.
    ///
    /// # Errors
    ///
    /// One sentence for the first part that does not.
    pub fn check(&self) -> Result<(), String> {
        check_id(&self.id).map_err(|err| err.to_string())?;
        check_name(&self.name).map_err(|err| err.to_string())?;
        check_weave_address(&self.address)?;
        if let Some(name) = &self.token_env
            && !env_name(name)
        {
            return Err(format!(
                "the token variable {name:?} is not 1 to 128 uppercase letters, digits, and _"
            ));
        }
        if self.source != Source::User {
            return Err(format!(
                "a weave's source is {}, and a weave is only the person's",
                self.source.word()
            ));
        }
        if let Some(runs) = &self.runs {
            runs.check()?;
            if self.address != runs.address() {
                return Err(format!(
                    "a weave Thread Flow runs answers at {}, not at {}",
                    runs.address(),
                    self.address
                ));
            }
        }
        self.check_settings()
    }

    /// Whether the settings fit `WEAVE-validate`.
    fn check_settings(&self) -> Result<(), String> {
        if self.settings.len() > WEAVE_SETTINGS_MOST {
            return Err(format!(
                "a weave holds more than {WEAVE_SETTINGS_MOST} settings"
            ));
        }
        for (at, setting) in self.settings.iter().enumerate() {
            setting.check()?;
            if self.token_env.as_deref() == Some(setting.name.as_str()) {
                return Err(format!(
                    "the setting {} is the weave's token variable",
                    setting.name
                ));
            }
            if self
                .settings
                .iter()
                .take(at)
                .any(|one| one.name == setting.name)
            {
                return Err(format!("two settings are named {}", setting.name));
            }
        }
        Ok(())
    }
}

/// Whether `address` is one a weave may answer at (`WEAVE-validate`): an
/// `http://` or `https://` URL of at most [`WEAVE_ADDRESS_BYTES`] bytes with
/// no control character, user, password, query, or fragment.
fn check_weave_address(address: &str) -> Result<(), String> {
    if address.len() > WEAVE_ADDRESS_BYTES {
        return Err(format!(
            "a weave's address is over {WEAVE_ADDRESS_BYTES} bytes"
        ));
    }
    if address.chars().any(char::is_control) {
        return Err(String::from("a weave's address holds a control character"));
    }
    let not_a_url = || String::from("a weave's address is not an http:// or https:// URL");
    let rest = address
        .strip_prefix("http://")
        .or_else(|| address.strip_prefix("https://"))
        .ok_or_else(not_a_url)?;
    if rest.contains('#') {
        return Err(String::from("a weave's address holds a fragment"));
    }
    if rest.contains('?') {
        return Err(String::from("a weave's address holds a query"));
    }
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.contains('@') {
        return Err(String::from("a weave's address holds a user or a password"));
    }
    if !weave_authority(authority) || rest.chars().any(char::is_whitespace) {
        return Err(not_a_url());
    }
    Ok(())
}

/// Whether `authority` is a host, with or without a port.
fn weave_authority(authority: &str) -> bool {
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port)),
        _ => (authority, None),
    };
    !host.is_empty() && port.is_none_or(|port| port.parse::<u16>().is_ok())
}

/// A knowledge base under the name a reading surface uses.
pub type KnowledgeBase = Knowledge;
/// One folder a knowledge base covers under the port's name.
pub type CoveredFolder = FolderRev;

/// The one registry the core and the program share.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    providers: Vec<RegistryProvider>,
    characters: Vec<CharacterSpec>,
    templates: Vec<CharacterTemplate>,
    mailboxes: Vec<MailAccount>,
    folders: Vec<Folder>,
    knowledge: Vec<Knowledge>,
    /// The knowledge bases the program ships, held here alone and never in
    /// the store, as the built-in templates are (`KB-builtin`).
    builtin_knowledge: Vec<Knowledge>,
    /// The document set each built-in base covers, by its folder id: the
    /// folder the program laid out (`KB-builtin`).
    document_sets: BTreeMap<String, PathBuf>,
    weaves: Vec<WeaveBody>,
    weave_tests: BTreeMap<String, WeaveTest>,
    weave_faults: BTreeMap<String, String>,
    roles: RoleAssignments,
}

impl Registry {
    /// A registry with the built-in providers and templates and nothing the
    /// person owns.
    #[must_use]
    pub fn new(
        builtin_providers: Vec<ProviderProfile>,
        templates: Vec<CharacterTemplate>,
    ) -> Registry {
        Registry {
            providers: builtin_providers
                .into_iter()
                .map(|profile| RegistryProvider {
                    profile,
                    source: Source::Builtin,
                })
                .collect(),
            characters: Vec::new(),
            templates,
            mailboxes: Vec::new(),
            folders: Vec::new(),
            knowledge: Vec::new(),
            builtin_knowledge: Vec::new(),
            document_sets: BTreeMap::new(),
            weaves: Vec::new(),
            weave_tests: BTreeMap::new(),
            weave_faults: BTreeMap::new(),
            roles: RoleAssignments::default(),
        }
    }

    /// Loads the person's resources and roles from `store`, and joins the
    /// built-in providers and templates the program has.
    ///
    /// # Errors
    ///
    /// Words for a resource the store cannot read, a resource that does not
    /// fit, or a provider id that is both built in and the person's.
    pub fn load(
        store: &dyn Store,
        mut builtin_providers: Vec<ProviderProfile>,
        templates: Vec<CharacterTemplate>,
    ) -> Result<Registry, String> {
        for template in &templates {
            template.check()?;
        }
        for profile in &builtin_providers {
            profile.check()?;
        }
        let mut providers: Vec<RegistryProvider> = builtin_providers
            .drain(..)
            .map(|profile| RegistryProvider {
                profile,
                source: Source::Builtin,
            })
            .collect();
        if let Some(one) = providers
            .iter()
            .enumerate()
            .find(|(at, one)| {
                providers
                    .iter()
                    .take(*at)
                    .any(|before| before.profile.id == one.profile.id)
            })
            .map(|(_, one)| one)
        {
            return Err(format!(
                "the built-in provider {} comes twice",
                one.profile.id
            ));
        }
        for resource in store
            .resources(Kind::Provider)
            .map_err(|err| format!("the providers: {err}"))?
        {
            if resource.source != Source::User {
                return Err(format!(
                    "the store holds a {} provider, and only the person's belong there",
                    resource.source.word()
                ));
            }
            let text = String::from_utf8(resource.body.clone())
                .map_err(|err| format!("the provider {}: {err}", resource.id))?;
            let profile = ProviderProfile::from_json(&text)?;
            if profile.id != resource.id {
                return Err(format!(
                    "the provider row {} holds the profile {}",
                    resource.id, profile.id
                ));
            }
            if providers.iter().any(|one| one.profile.id == profile.id) {
                return Err(format!(
                    "the provider {} is both built in and the person's",
                    profile.id
                ));
            }
            providers.push(RegistryProvider {
                profile,
                source: Source::User,
            });
        }
        let mut characters = Vec::new();
        for resource in store
            .resources(Kind::Character)
            .map_err(|err| format!("the characters: {err}"))?
        {
            if resource.source != Source::User {
                return Err(format!(
                    "the store holds a {} character, and only the person's belong there",
                    resource.source.word()
                ));
            }
            let text = String::from_utf8(resource.body.clone())
                .map_err(|err| format!("the character {}: {err}", resource.id))?;
            let spec = CharacterSpec::from_json(&text)?;
            if spec.id != resource.id {
                return Err(format!(
                    "the character row {} holds the character {}",
                    resource.id, spec.id
                ));
            }
            if !providers
                .iter()
                .any(|one| one.profile.id == spec.provider && one.profile.enabled)
            {
                return Err(format!(
                    "the character {} names the provider {}, which is missing or disabled",
                    spec.name, spec.provider
                ));
            }
            characters.push(spec);
        }
        let mut mailboxes = Vec::new();
        for resource in store
            .resources(Kind::Mailbox)
            .map_err(|err| format!("the mailboxes: {err}"))?
        {
            if resource.source != Source::User {
                return Err(format!(
                    "the store holds a {} mailbox, and only the person's belong there",
                    resource.source.word()
                ));
            }
            let text = String::from_utf8(resource.body.clone())
                .map_err(|err| format!("the mailbox {}: {err}", resource.id))?;
            let account = MailAccount::from_json(&text)?;
            if account.id != resource.id {
                return Err(format!(
                    "the mailbox row {} holds the mailbox {}",
                    resource.id, account.id
                ));
            }
            mailboxes.push(account);
        }
        let mut folders = Vec::new();
        for resource in store
            .resources(Kind::Folder)
            .map_err(|err| format!("the folders: {err}"))?
        {
            if resource.source != Source::User {
                return Err(format!(
                    "the store holds a {} folder, and only the person's belong there",
                    resource.source.word()
                ));
            }
            let text = String::from_utf8(resource.body.clone())
                .map_err(|err| format!("the folder {}: {err}", resource.id))?;
            let folder = Folder::from_json(&text)?;
            if folder.id != resource.id {
                return Err(format!(
                    "the folder row {} holds the folder {}",
                    resource.id, folder.id
                ));
            }
            folders.push(folder);
        }
        folders.sort_by(|a, b| a.name.cmp(&b.name));
        let mut knowledge = Vec::new();
        for resource in store
            .resources(Kind::Knowledge)
            .map_err(|err| format!("the knowledge bases: {err}"))?
        {
            if resource.source != Source::User {
                return Err(format!(
                    "the store holds a {} knowledge base, and only the person's belong there",
                    resource.source.word()
                ));
            }
            let text = String::from_utf8(resource.body.clone())
                .map_err(|err| format!("the knowledge base {}: {err}", resource.id))?;
            let base = Knowledge::from_json(&text)?;
            if base.id != resource.id {
                return Err(format!(
                    "the knowledge base row {} holds the base {}",
                    resource.id, base.id
                ));
            }
            for covered in &base.folders {
                if !folders.iter().any(|folder| folder.id == covered.folder) {
                    return Err(format!(
                        "the knowledge base {} covers the folder {}, which is not registered",
                        base.id, covered.folder
                    ));
                }
            }
            knowledge.push(base);
        }
        knowledge.sort_by(|a, b| a.name.cmp(&b.name));
        let mut weaves = Vec::new();
        for resource in store
            .resources(Kind::Weave)
            .map_err(|err| format!("the weaves: {err}"))?
        {
            if resource.source != Source::User {
                return Err(format!(
                    "the store holds a {} weave, and only the person's belong there",
                    resource.source.word()
                ));
            }
            let text = String::from_utf8(resource.body.clone())
                .map_err(|err| format!("the weave {}: {err}", resource.id))?;
            let weave = WeaveBody::from_json(&text)?;
            if weave.id != resource.id {
                return Err(format!(
                    "the weave row {} holds the weave {}",
                    resource.id, weave.id
                ));
            }
            weaves.push(weave);
        }
        weaves.sort_by(|a, b| a.name.cmp(&b.name));
        let roles = match store
            .setting(ROLES)
            .map_err(|err| format!("the roles: {err}"))?
        {
            None => RoleAssignments::default(),
            Some(body) => {
                let text = String::from_utf8(body).map_err(|err| format!("the roles: {err}"))?;
                RoleAssignments::from_json(&text)?
            }
        };
        Ok(Registry {
            providers,
            characters,
            templates,
            mailboxes,
            folders,
            knowledge,
            builtin_knowledge: Vec::new(),
            document_sets: BTreeMap::new(),
            weaves,
            weave_tests: BTreeMap::new(),
            weave_faults: BTreeMap::new(),
            roles,
        })
    }

    /// Every provider, built-in and the person's.
    #[must_use]
    pub fn providers(&self) -> &[RegistryProvider] {
        &self.providers
    }

    /// One provider by id.
    #[must_use]
    pub fn provider(&self, id: &str) -> Option<&ProviderProfile> {
        self.providers
            .iter()
            .find(|one| one.profile.id == id)
            .map(|one| &one.profile)
    }

    /// One provider's source.
    #[must_use]
    pub fn provider_source(&self, id: &str) -> Option<Source> {
        self.providers
            .iter()
            .find(|one| one.profile.id == id)
            .map(|one| one.source)
    }

    /// The person's provider, when the id names one.
    #[must_use]
    pub fn user_provider(&self, id: &str) -> Option<&ProviderProfile> {
        self.providers
            .iter()
            .find(|one| one.profile.id == id && one.source == Source::User)
            .map(|one| &one.profile)
    }

    /// Every character the person owns, in name order.
    #[must_use]
    pub fn characters(&self) -> &[CharacterSpec] {
        &self.characters
    }

    /// One character by id.
    #[must_use]
    pub fn character(&self, id: &str) -> Option<&CharacterSpec> {
        self.characters.iter().find(|one| one.id == id)
    }

    /// One character by the name a card's doer carries.
    #[must_use]
    pub fn character_named(&self, name: &str) -> Option<&CharacterSpec> {
        self.characters.iter().find(|one| one.name == name)
    }

    /// Every built-in template.
    #[must_use]
    pub fn templates(&self) -> &[CharacterTemplate] {
        &self.templates
    }

    /// One template by id.
    #[must_use]
    pub fn template(&self, id: &str) -> Option<&CharacterTemplate> {
        self.templates.iter().find(|one| one.id == id)
    }

    /// Every mailbox the person connected, in name order.
    #[must_use]
    pub fn mailboxes(&self) -> &[MailAccount] {
        &self.mailboxes
    }

    /// One mailbox by id.
    #[must_use]
    pub fn mailbox(&self, id: &str) -> Option<&MailAccount> {
        self.mailboxes.iter().find(|one| one.id == id)
    }

    /// Every folder the person registered, in name order.
    #[must_use]
    pub fn folders(&self) -> &[Folder] {
        &self.folders
    }

    /// One folder by id.
    #[must_use]
    pub fn folder(&self, id: &str) -> Option<&Folder> {
        self.folders.iter().find(|one| one.id == id)
    }

    /// One folder by the name a person reads.
    #[must_use]
    pub fn folder_named(&self, name: &str) -> Option<&Folder> {
        self.folders.iter().find(|one| one.name == name)
    }

    /// Registers one of the person's folders.
    ///
    /// # Errors
    ///
    /// Words for a folder that does not fit, an id or name already taken, or
    /// a store that refuses the write.
    pub fn add_folder(
        &mut self,
        store: &mut dyn Store,
        folder: Folder,
        now: SystemTime,
    ) -> Result<(), String> {
        folder.check()?;
        if self.folder(&folder.id).is_some() {
            return Err(format!("the folder {} is already known", folder.id));
        }
        if self.folder_named(&folder.name).is_some() {
            return Err(format!(
                "the folder name {:?} is already taken",
                folder.name
            ));
        }
        let body = folder.to_json()?.into_bytes();
        let resource = Resource::new(
            Kind::Folder,
            &folder.id,
            &folder.name,
            Source::User,
            body,
            now,
        )
        .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the folder: {err}"))?;
        self.folders.push(folder);
        self.folders.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Replaces one of the person's folders.
    ///
    /// # Errors
    ///
    /// Words for a folder that does not fit, a missing folder, a name already
    /// taken, or a store that refuses the write.
    pub fn update_folder(
        &mut self,
        store: &mut dyn Store,
        folder: Folder,
        now: SystemTime,
    ) -> Result<(), String> {
        folder.check()?;
        if self.folder(&folder.id).is_none() {
            return Err(format!("there is no folder {}", folder.id));
        }
        if self
            .folders
            .iter()
            .any(|one| one.id != folder.id && one.name == folder.name)
        {
            return Err(format!(
                "the folder name {:?} is already taken",
                folder.name
            ));
        }
        let mut resource = store
            .resource(Kind::Folder, &folder.id)
            .map_err(|err| format!("the folder: {err}"))?
            .ok_or_else(|| format!("the folder {} is not in the store", folder.id))?;
        let body = folder.to_json()?.into_bytes();
        resource
            .update(&folder.name, body, now)
            .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the folder: {err}"))?;
        if let Some(one) = self.folders.iter_mut().find(|one| one.id == folder.id) {
            *one = folder;
        }
        self.folders.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Removes one of the person's folders.
    ///
    /// # Errors
    ///
    /// Words for a missing folder or a store that refuses the write.
    pub fn remove_folder(&mut self, store: &mut dyn Store, id: &str) -> Result<(), String> {
        if self.folder(id).is_none() {
            return Err(format!("there is no folder {id}"));
        }
        if let Some(base) = self.knowledge.iter().find(|one| one.covers(id)) {
            return Err(format!(
                "the knowledge base {} covers the folder {id} and it cannot be removed",
                base.id
            ));
        }
        store
            .remove_resource(Kind::Folder, id)
            .map_err(|err| format!("the folder: {err}"))?;
        self.folders.retain(|one| one.id != id);
        Ok(())
    }

    /// Removes one of the person's folders when no card names it. A folder
    /// a card still names is refused (`FOLD-remove`).
    ///
    /// # Errors
    ///
    /// Words for a missing folder, a card that still names it, or a store
    /// that refuses the write.
    pub fn remove_folder_when_unused(
        &mut self,
        store: &mut dyn Store,
        id: &str,
        cards: &[u64],
    ) -> Result<(), String> {
        if self.folder(id).is_none() {
            return Err(format!("there is no folder {id}"));
        }
        if let Some(card) = cards.first() {
            return Err(format!(
                "the folder {id} is named by card {card} and cannot be removed"
            ));
        }
        self.remove_folder(store, id)
    }

    /// Removes one of the person's folders when no card names it.
    ///
    /// # Errors
    ///
    /// Words for a missing folder or a store that refuses the write.
    pub fn remove_unused_folder(&mut self, store: &mut dyn Store, id: &str) -> Result<(), String> {
        self.remove_folder(store, id)
    }

    /// Every knowledge base the person registered, in name order.
    #[must_use]
    pub fn knowledge(&self) -> &[Knowledge] {
        &self.knowledge
    }

    /// One knowledge base by id.
    #[must_use]
    pub fn knowledge_base(&self, id: &str) -> Option<&Knowledge> {
        self.knowledge.iter().find(|one| one.id == id)
    }

    /// One knowledge base by id, under the shorter accessor name.
    #[must_use]
    pub fn base(&self, id: &str) -> Option<&Knowledge> {
        self.knowledge_base(id)
    }

    /// One knowledge base by the name a person reads.
    #[must_use]
    pub fn knowledge_named(&self, name: &str) -> Option<&Knowledge> {
        self.knowledge.iter().find(|one| one.name == name)
    }

    /// The knowledge bases the program ships, in name order (`KB-builtin`).
    #[must_use]
    pub fn builtin_knowledge(&self) -> &[Knowledge] {
        &self.builtin_knowledge
    }

    /// One knowledge base the program ships, by id.
    #[must_use]
    pub fn builtin_base(&self, id: &str) -> Option<&Knowledge> {
        self.builtin_knowledge.iter().find(|one| one.id == id)
    }

    /// The folder a built-in base's document set was laid out in, by the
    /// covered folder's id (`KB-builtin`).
    #[must_use]
    pub fn document_set(&self, id: &str) -> Option<&Path> {
        self.document_sets.get(id).map(PathBuf::as_path)
    }

    /// Ships one knowledge base the program carries, over the one document
    /// set it laid out at `path` (`KB-builtin`). The base stays in the
    /// registry alone; nothing is written to the store.
    ///
    /// # Errors
    ///
    /// Words for a base that does not fit, is not built in, covers other
    /// than one folder, or takes an id or a name already held, and for a
    /// `path` that is not a folder.
    pub fn ship_knowledge(&mut self, knowledge: Knowledge, path: &Path) -> Result<(), String> {
        knowledge.check()?;
        if knowledge.source != Source::Builtin {
            return Err(format!(
                "the knowledge base {} is the person's, not the program's",
                knowledge.id
            ));
        }
        let [covered] = knowledge.folders.as_slice() else {
            return Err(format!(
                "the built-in knowledge base {} covers other than one document set",
                knowledge.id
            ));
        };
        if !path.is_dir() {
            return Err(format!(
                "the document set {} is not a folder that exists",
                covered.folder
            ));
        }
        if self.folder(&covered.folder).is_some()
            || self.document_sets.contains_key(&covered.folder)
        {
            return Err(format!("the folder {} is already known", covered.folder));
        }
        if self.knowledge_base(&knowledge.id).is_some()
            || self.builtin_base(&knowledge.id).is_some()
        {
            return Err(format!(
                "the knowledge base {} is already known",
                knowledge.id
            ));
        }
        if self.knowledge_named(&knowledge.name).is_some()
            || self
                .builtin_knowledge
                .iter()
                .any(|one| one.name == knowledge.name)
        {
            return Err(format!(
                "the knowledge base name {:?} is already taken",
                knowledge.name
            ));
        }
        self.document_sets
            .insert(covered.folder.clone(), path.to_path_buf());
        self.builtin_knowledge.push(knowledge);
        self.builtin_knowledge.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Registers one of the person's knowledge bases.
    ///
    /// # Errors
    ///
    /// Words for a base that does not fit, a covered folder that is not
    /// registered, an id or name already taken, or a store that refuses the
    /// write.
    pub fn add_knowledge(
        &mut self,
        store: &mut dyn Store,
        knowledge: Knowledge,
        now: SystemTime,
    ) -> Result<(), String> {
        knowledge.check()?;
        self.check_covers(&knowledge)?;
        if self.builtin_base(&knowledge.id).is_some()
            || self
                .builtin_knowledge
                .iter()
                .any(|one| one.name == knowledge.name)
        {
            return Err(format!(
                "the knowledge base {} or its name is the program's own",
                knowledge.id
            ));
        }
        if self.knowledge_base(&knowledge.id).is_some() {
            return Err(format!(
                "the knowledge base {} is already known",
                knowledge.id
            ));
        }
        if self.knowledge_named(&knowledge.name).is_some() {
            return Err(format!(
                "the knowledge base name {:?} is already taken",
                knowledge.name
            ));
        }
        let body = knowledge.to_json()?.into_bytes();
        let resource = Resource::new(
            Kind::Knowledge,
            &knowledge.id,
            &knowledge.name,
            Source::User,
            body,
            now,
        )
        .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the knowledge base: {err}"))?;
        self.knowledge.push(knowledge);
        self.knowledge.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Replaces one of the person's knowledge bases.
    ///
    /// # Errors
    ///
    /// Words for a base that does not fit, a covered folder that is not
    /// registered, a missing base, a name already taken, or a store that
    /// refuses the write.
    pub fn update_knowledge(
        &mut self,
        store: &mut dyn Store,
        knowledge: Knowledge,
        now: SystemTime,
    ) -> Result<(), String> {
        knowledge.check()?;
        self.check_covers(&knowledge)?;
        if self.knowledge_base(&knowledge.id).is_none() {
            return Err(format!("there is no knowledge base {}", knowledge.id));
        }
        if self
            .knowledge
            .iter()
            .any(|one| one.id != knowledge.id && one.name == knowledge.name)
        {
            return Err(format!(
                "the knowledge base name {:?} is already taken",
                knowledge.name
            ));
        }
        let mut resource = store
            .resource(Kind::Knowledge, &knowledge.id)
            .map_err(|err| format!("the knowledge base: {err}"))?
            .ok_or_else(|| format!("the knowledge base {} is not in the store", knowledge.id))?;
        let body = knowledge.to_json()?.into_bytes();
        resource
            .update(&knowledge.name, body, now)
            .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the knowledge base: {err}"))?;
        if let Some(one) = self.knowledge.iter_mut().find(|one| one.id == knowledge.id) {
            *one = knowledge;
        }
        self.knowledge.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Removes one of the person's knowledge bases. Removing an index loses
    /// no work; a later rebuild gives the same hits at the same revisions.
    ///
    /// # Errors
    ///
    /// Words for a missing base or a store that refuses the write.
    pub fn remove_knowledge(&mut self, store: &mut dyn Store, id: &str) -> Result<(), String> {
        if self.knowledge_base(id).is_none() {
            return Err(format!("there is no knowledge base {id}"));
        }
        store
            .remove_resource(Kind::Knowledge, id)
            .map_err(|err| format!("the knowledge base: {err}"))?;
        self.knowledge.retain(|one| one.id != id);
        Ok(())
    }

    /// Removes one of the person's knowledge bases under the shorter name.
    ///
    /// # Errors
    ///
    /// As [`Registry::remove_knowledge`].
    pub fn remove_base(&mut self, store: &mut dyn Store, id: &str) -> Result<(), String> {
        self.remove_knowledge(store, id)
    }

    fn check_covers(&self, knowledge: &Knowledge) -> Result<(), String> {
        for covered in &knowledge.folders {
            if self.folder(&covered.folder).is_none() {
                return Err(format!(
                    "the knowledge base {} covers the folder {}, which is not registered",
                    knowledge.id, covered.folder
                ));
            }
        }
        Ok(())
    }

    /// Adds one of the person's mailboxes.
    ///
    /// # Errors
    ///
    /// Words for an account that does not fit, an id or label already taken,
    /// or a store that refuses the write.
    pub fn add_mailbox(
        &mut self,
        store: &mut dyn Store,
        account: MailAccount,
        now: SystemTime,
    ) -> Result<(), String> {
        account.check()?;
        if self.mailbox(&account.id).is_some() {
            return Err(format!("the mailbox {} is already known", account.id));
        }
        if self.mailboxes.iter().any(|one| one.label == account.label) {
            return Err(format!(
                "the mailbox name {:?} is already taken",
                account.label
            ));
        }
        let body = account.to_json()?.into_bytes();
        let resource = Resource::new(
            Kind::Mailbox,
            &account.id,
            &account.label,
            Source::User,
            body,
            now,
        )
        .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the mailbox: {err}"))?;
        self.mailboxes.push(account);
        self.mailboxes.sort_by(|a, b| a.label.cmp(&b.label));
        Ok(())
    }

    /// Replaces one of the person's mailboxes.
    ///
    /// # Errors
    ///
    /// Words for an account that does not fit, a missing mailbox, a label
    /// already taken, or a store that refuses the write.
    pub fn update_mailbox(
        &mut self,
        store: &mut dyn Store,
        account: MailAccount,
        now: SystemTime,
    ) -> Result<(), String> {
        account.check()?;
        if self.mailbox(&account.id).is_none() {
            return Err(format!("there is no mailbox {}", account.id));
        }
        if self
            .mailboxes
            .iter()
            .any(|one| one.id != account.id && one.label == account.label)
        {
            return Err(format!(
                "the mailbox name {:?} is already taken",
                account.label
            ));
        }
        let mut resource = store
            .resource(Kind::Mailbox, &account.id)
            .map_err(|err| format!("the mailbox: {err}"))?
            .ok_or_else(|| format!("the mailbox {} is not in the store", account.id))?;
        let body = account.to_json()?.into_bytes();
        resource
            .update(&account.label, body, now)
            .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the mailbox: {err}"))?;
        if let Some(one) = self.mailboxes.iter_mut().find(|one| one.id == account.id) {
            *one = account;
        }
        self.mailboxes.sort_by(|a, b| a.label.cmp(&b.label));
        Ok(())
    }

    /// Removes one of the person's mailboxes.
    ///
    /// # Errors
    ///
    /// Words for a missing mailbox or a store that refuses the write.
    pub fn remove_mailbox(&mut self, store: &mut dyn Store, id: &str) -> Result<(), String> {
        if self.mailbox(id).is_none() {
            return Err(format!("there is no mailbox {id}"));
        }
        store
            .remove_resource(Kind::Mailbox, id)
            .map_err(|err| format!("the mailbox: {err}"))?;
        self.mailboxes.retain(|one| one.id != id);
        Ok(())
    }

    /// Every weave the person added, in name order.
    #[must_use]
    pub fn weaves(&self) -> &[WeaveBody] {
        &self.weaves
    }

    /// One weave by id.
    #[must_use]
    pub fn weave(&self, id: &str) -> Option<&WeaveBody> {
        self.weaves.iter().find(|one| one.id == id)
    }

    /// The result of one weave's last test, or none when it was not tested
    /// since the registry was loaded.
    #[must_use]
    pub fn weave_test(&self, id: &str) -> Option<&WeaveTest> {
        self.weave_tests.get(id)
    }

    /// Keeps the result of one weave's test, in memory only: a test changes
    /// no resource (`WEAVE-test`).
    ///
    /// # Errors
    ///
    /// Words for a missing weave.
    pub fn set_weave_test(&mut self, id: &str, test: WeaveTest) -> Result<(), String> {
        if self.weave(id).is_none() {
            return Err(format!("there is no weave {id}"));
        }
        self.weave_tests.insert(id.to_owned(), test);
        Ok(())
    }

    /// Why Thread Flow did not start one weave, or none: it runs, or Thread
    /// Flow does not run it (`WEAVE-runs-fault`).
    #[must_use]
    pub fn weave_fault(&self, id: &str) -> Option<&str> {
        self.weave_faults.get(id).map(String::as_str)
    }

    /// Keeps why Thread Flow did not start one weave, or with none lets the
    /// last reason go, in memory only: a start changes no resource
    /// (`WEAVE-runs-fault`). A weave the registry does not hold keeps none.
    pub fn set_weave_fault(&mut self, id: &str, fault: Option<String>) {
        match fault.filter(|_| self.weave(id).is_some()) {
            Some(fault) => self.weave_faults.insert(id.to_owned(), fault),
            None => self.weave_faults.remove(id),
        };
    }

    /// Refuses a weave that does not fit the registry, and one whose id or
    /// name another weave already holds (`WEAVE-validate`, `WEAVE-builtin`).
    /// Both adds ask this one place, so neither can drift from the other.
    fn takes(&self, weave: &WeaveBody) -> Result<(), String> {
        weave.check()?;
        if self.weave(&weave.id).is_some() {
            return Err(format!("the weave {} is already known", weave.id));
        }
        if self.weaves.iter().any(|one| one.name == weave.name) {
            return Err(format!("the weave name {:?} is already taken", weave.name));
        }
        Ok(())
    }

    /// Ships a weave the program holds itself, as it ships a knowledge base:
    /// the registry holds it beside the person's, and the store holds none of
    /// it, so each start brings it back (`WEAVE-builtin`). The person adds
    /// nothing, and a weave the store already holds under that id or name
    /// refuses the ship, so neither shadows the other.
    ///
    /// # Errors
    ///
    /// Words for a weave that does not fit, or an id or name a weave already
    /// holds.
    pub fn ship_weave(&mut self, weave: WeaveBody) -> Result<(), String> {
        self.takes(&weave)?;
        self.weaves.push(weave);
        self.weaves.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Adds one of the person's weaves (`WEAVE-validate`). A refused weave
    /// changes nothing.
    ///
    /// # Errors
    ///
    /// Words for a weave that does not fit, an id or name already taken, or
    /// a store that refuses the write.
    pub fn add_weave(
        &mut self,
        store: &mut dyn Store,
        weave: WeaveBody,
        now: SystemTime,
    ) -> Result<(), String> {
        self.takes(&weave)?;
        let body = weave.to_json()?.into_bytes();
        let resource = Resource::new(Kind::Weave, &weave.id, &weave.name, Source::User, body, now)
            .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the weave: {err}"))?;
        self.weaves.push(weave);
        self.weaves.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Removes one of the person's weaves. It sends nothing to the running
    /// weave and deletes no record (`WEAVE-remove`).
    ///
    /// # Errors
    ///
    /// Words for a missing weave or a store that refuses the write.
    pub fn remove_weave(&mut self, store: &mut dyn Store, id: &str) -> Result<(), String> {
        if self.weave(id).is_none() {
            return Err(format!("there is no weave {id}"));
        }
        store
            .remove_resource(Kind::Weave, id)
            .map_err(|err| format!("the weave: {err}"))?;
        self.weaves.retain(|one| one.id != id);
        self.weave_tests.remove(id);
        self.weave_faults.remove(id);
        Ok(())
    }

    /// The role assignments.
    #[must_use]
    pub fn roles(&self) -> &RoleAssignments {
        &self.roles
    }

    /// The first enabled character in name order.
    #[must_use]
    pub fn default_character(&self) -> Option<&CharacterSpec> {
        self.characters.iter().find(|one| one.enabled)
    }

    /// The character a role runs as: the one it names when that one is
    /// enabled, else the default character.
    #[must_use]
    pub fn character_for(&self, role: Role) -> Option<&CharacterSpec> {
        self.roles
            .get(role)
            .and_then(|name| self.character_named(name))
            .filter(|one| one.enabled)
            .or_else(|| self.default_character())
    }

    /// The doers the cast offers, in name order.
    #[must_use]
    pub fn doers(&self, slots: Slots) -> Vec<DoerInfo> {
        self.characters
            .iter()
            .filter(|one| one.enabled)
            .map(|one| one.doer(slots))
            .collect()
    }

    /// Writes the role assignments to `store`.
    ///
    /// # Errors
    ///
    /// Words for a store that refuses the write, or roles the JSON writer
    /// refuses.
    pub fn keep_roles(&self, store: &mut dyn Store) -> Result<(), String> {
        let text = self.roles.to_json()?;
        store
            .keep_setting(ROLES, text.as_bytes())
            .map_err(|err| format!("the roles: {err}"))
    }

    /// Adds one of the person's providers.
    ///
    /// # Errors
    ///
    /// Words for a profile that does not fit, an id or label already taken,
    /// or a store that refuses the write.
    pub fn add_provider(
        &mut self,
        store: &mut dyn Store,
        profile: ProviderProfile,
        now: SystemTime,
    ) -> Result<(), String> {
        profile.check()?;
        if self.provider(&profile.id).is_some() {
            return Err(format!("the provider {} is already known", profile.id));
        }
        if self
            .providers
            .iter()
            .any(|one| one.profile.label == profile.label)
        {
            return Err(format!(
                "the provider name {:?} is already taken",
                profile.label
            ));
        }
        let body = profile.to_json()?.into_bytes();
        let resource = Resource::new(
            Kind::Provider,
            &profile.id,
            &profile.label,
            Source::User,
            body,
            now,
        )
        .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the provider: {err}"))?;
        self.providers.push(RegistryProvider {
            profile,
            source: Source::User,
        });
        Ok(())
    }

    /// Replaces one of the person's providers.
    ///
    /// # Errors
    ///
    /// Words for a prompt that does not fit, a built-in provider, a label
    /// already taken, or a store that refuses the write.
    pub fn update_provider(
        &mut self,
        store: &mut dyn Store,
        profile: ProviderProfile,
        now: SystemTime,
    ) -> Result<(), String> {
        profile.check()?;
        if self.provider_source(&profile.id) != Some(Source::User) {
            return Err(format!(
                "the provider {} is not one the person made",
                profile.id
            ));
        }
        if self
            .providers
            .iter()
            .any(|one| one.profile.id != profile.id && one.profile.label == profile.label)
        {
            return Err(format!(
                "the provider name {:?} is already taken",
                profile.label
            ));
        }
        let mut resource = store
            .resource(Kind::Provider, &profile.id)
            .map_err(|err| format!("the provider: {err}"))?
            .ok_or_else(|| format!("the provider {} is not in the store", profile.id))?;
        let body = profile.to_json()?.into_bytes();
        resource
            .update(&profile.label, body, now)
            .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the provider: {err}"))?;
        if let Some(one) = self
            .providers
            .iter_mut()
            .find(|one| one.profile.id == profile.id)
        {
            one.profile = profile;
        }
        Ok(())
    }

    /// Records a provider test on the registry, and on the store when the
    /// provider is the person's.
    ///
    /// # Errors
    ///
    /// Words for a missing provider or a store that refuses the write.
    pub fn set_test(
        &mut self,
        store: &mut dyn Store,
        id: &str,
        test: ProviderTest,
        now: SystemTime,
    ) -> Result<(), String> {
        let Some(at) = self.providers.iter().position(|one| one.profile.id == id) else {
            return Err(format!("there is no provider {id}"));
        };
        let Some(entry) = self.providers.get_mut(at) else {
            return Err(format!("there is no provider {id}"));
        };
        let mut profile = entry.profile.clone();
        profile.last_test = Some(test);
        let user = entry.source == Source::User;
        if user {
            self.update_provider(store, profile, now)?;
        } else {
            entry.profile = profile;
        }
        Ok(())
    }

    /// Removes one of the person's providers, when no character uses it.
    ///
    /// # Errors
    ///
    /// Words for a built-in provider, a provider a character uses, or a
    /// store that refuses the write.
    pub fn remove_provider(&mut self, store: &mut dyn Store, id: &str) -> Result<(), String> {
        if self.provider_source(id) != Some(Source::User) {
            return Err(format!("the provider {id} is not one the person made"));
        }
        if let Some(one) = self.characters.iter().find(|one| one.provider == id) {
            return Err(format!("the character {} uses the provider {id}", one.name));
        }
        store
            .remove_resource(Kind::Provider, id)
            .map_err(|err| format!("the provider: {err}"))?;
        self.providers.retain(|one| one.profile.id != id);
        Ok(())
    }

    /// Clones a template into one of the person's characters.
    ///
    /// # Errors
    ///
    /// Words for a missing template or provider, a name already taken, a
    /// character that does not fit, or a store that refuses the write.
    #[allow(
        clippy::too_many_arguments,
        reason = "a clone's five names are the fields of the form that makes it"
    )]
    pub fn clone_character(
        &mut self,
        store: &mut dyn Store,
        template_id: &str,
        id: &str,
        name: &str,
        provider: &str,
        model: &str,
        now: SystemTime,
    ) -> Result<(), String> {
        let template = self
            .template(template_id)
            .cloned()
            .ok_or_else(|| format!("there is no template {template_id}"))?;
        if self.provider(provider).is_none_or(|one| !one.enabled) {
            return Err(format!("the provider {provider} is missing or disabled"));
        }
        if self.character(id).is_some() {
            return Err(format!("the character id {id} is already known"));
        }
        if self.character_named(name).is_some() {
            return Err(format!("the character name {name:?} is already taken"));
        }
        let spec = CharacterSpec::from_template(&template, id, name, provider, model);
        spec.check()?;
        let body = spec.to_json()?.into_bytes();
        let resource = Resource::new(Kind::Character, id, name, Source::User, body, now)
            .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the character: {err}"))?;
        self.characters.push(spec);
        self.characters.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Replaces one of the person's characters.
    ///
    /// # Errors
    ///
    /// Words for a character that does not fit, a missing provider, a name
    /// already taken, or a store that refuses the write.
    pub fn update_character(
        &mut self,
        store: &mut dyn Store,
        spec: CharacterSpec,
        now: SystemTime,
    ) -> Result<(), String> {
        spec.check()?;
        if self.characters.iter().all(|one| one.id != spec.id) {
            return Err(format!("there is no character {}", spec.id));
        }
        if self.provider(&spec.provider).is_none_or(|one| !one.enabled) {
            return Err(format!(
                "the provider {} is missing or disabled",
                spec.provider
            ));
        }
        if self
            .characters
            .iter()
            .any(|one| one.id != spec.id && one.name == spec.name)
        {
            return Err(format!(
                "the character name {:?} is already taken",
                spec.name
            ));
        }
        let mut resource = store
            .resource(Kind::Character, &spec.id)
            .map_err(|err| format!("the character: {err}"))?
            .ok_or_else(|| format!("the character {} is not in the store", spec.id))?;
        let body = spec.to_json()?.into_bytes();
        resource
            .update(&spec.name, body, now)
            .map_err(|err| err.to_string())?;
        store
            .keep_resource(&resource)
            .map_err(|err| format!("the character: {err}"))?;
        if let Some(one) = self.characters.iter_mut().find(|one| one.id == spec.id) {
            *one = spec;
        }
        self.characters.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// Removes one of the person's characters and clears any role that
    /// named it.
    ///
    /// # Errors
    ///
    /// Words for a missing character or a store that refuses the write.
    pub fn remove_character(&mut self, store: &mut dyn Store, id: &str) -> Result<(), String> {
        let Some(spec) = self.character(id).cloned() else {
            return Err(format!("there is no character {id}"));
        };
        store
            .remove_resource(Kind::Character, id)
            .map_err(|err| format!("the character: {err}"))?;
        self.characters.retain(|one| one.id != id);
        let roles = Role::ALL;
        let mut changed = false;
        for role in roles {
            if self.roles.get(role) == Some(spec.name.as_str()) {
                self.roles.set(role, None);
                changed = true;
            }
        }
        if changed {
            self.keep_roles(store)?;
        }
        Ok(())
    }

    /// Assigns one of the person's enabled characters to a role.
    ///
    /// # Errors
    ///
    /// Words for a missing or disabled character, or a store that refuses
    /// the write.
    pub fn assign(
        &mut self,
        store: &mut dyn Store,
        role: Role,
        character: &str,
    ) -> Result<(), String> {
        let spec = self
            .character_named(character)
            .filter(|one| one.enabled)
            .ok_or_else(|| format!("the character {character} is missing or disabled"))?;
        let old = self.roles.get(role).map(str::to_owned);
        self.roles.set(role, Some(spec.name.clone()));
        if let Err(err) = self.keep_roles(store) {
            self.roles.set(role, old);
            return Err(err);
        }
        Ok(())
    }
}

fn yes() -> bool {
    true
}

fn zdr_preferences() -> Preferences {
    Preferences {
        zdr: true,
        ..Preferences::default()
    }
}

fn env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

fn check_prompt(prompt: &str) -> Result<(), String> {
    if prompt.trim().is_empty() || prompt.len() > PROMPT_BYTES {
        return Err(format!(
            "a character prompt is empty or over {PROMPT_BYTES} bytes"
        ));
    }
    Ok(())
}

fn check_capabilities(capabilities: &[String]) -> Result<(), String> {
    if capabilities.len() > CAPABILITIES_MOST {
        return Err(format!(
            "a character holds more than {CAPABILITIES_MOST} capabilities"
        ));
    }
    if let Some(capability) = capabilities.iter().find(|one| {
        one.trim().is_empty() || one.len() > CAPABILITY_BYTES || one.chars().any(char::is_control)
    }) {
        return Err(format!(
            "the capability {capability:?} is empty, too long, or holds a control character"
        ));
    }
    Ok(())
}

fn check_tools(tools: &[Tool]) -> Result<(), String> {
    let mut seen = Vec::new();
    for tool in tools {
        if seen.contains(tool) {
            return Err(format!("the tool {} comes twice", tool.name()));
        }
        seen.push(*tool);
    }
    Ok(())
}
