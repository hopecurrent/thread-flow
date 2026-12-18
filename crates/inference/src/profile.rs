// SPDX-License-Identifier: LicenseRef-Proprietary
//! What one host states about itself, as data. The base
//! holds what every host has; a quirk lives in the host's own profile and
//! nowhere else.

use crate::call::Reasoning;
use serde::{Deserialize, Serialize};

/// The field a host's wire takes a reasoning effort in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EffortField {
    /// `reasoning: {"effort": ...}`, the object of OpenRouter's reasoning
    /// tokens guide; Ollama's OpenAI compatibility page takes it too.
    #[default]
    Reasoning,
    /// `reasoning_effort`, the field of `CreateChatCompletionRequest` in the
    /// OpenAI OpenAPI document; Ollama's and llama.cpp's servers take it.
    ReasoningEffort,
}

/// The wire a host speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Api {
    /// OpenAI's chat completions, which most hosts speak.
    ChatCompletions,
    /// OpenRouter's typed decisions, which answers questions with
    /// probabilities instead of words.
    Decisions,
}

/// Where a host on the device says how many tokens a model reads as it runs
/// now, which can differ from what the model was trained to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContextFrom {
    /// Ollama's `/api/ps`, which names the context of each model while it is
    /// loaded: the one the server was started with, which its
    /// OpenAI-compatible wire cannot change for one request.
    OllamaLoaded,
}

/// The differences a host states. Every field names one thing, and a host
/// that departs from the wire states it here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quirks {
    /// Whether the host streams an answer.
    pub streams: bool,
    /// Whether the host takes a temperature; a host that manages it says no.
    pub temperature: bool,
    /// Whether the host takes a JSON schema for the answer's shape.
    pub json_schema: bool,
    /// Whether the host takes the serving preferences, as OpenRouter does.
    pub preferences: bool,
    /// The reasoning effort sent for a call that states none; none sends
    /// nothing, and the host's own default holds (`INF-effort`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<Reasoning>,
    /// The field the host takes a reasoning effort in.
    pub effort_field: EffortField,
}

/// One host: where it is, which wire it speaks, and what it states about
/// itself. The credential stays with the adapter that sends, never here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// The name a call uses to reach this host.
    pub name: String,
    /// Where the host is, such as `https://openrouter.ai/api/v1`.
    pub base_url: String,
    /// Which wire the host speaks.
    pub api: Api,
    /// The model ids this host serves, when the profile states them.
    #[serde(default)]
    pub models: Vec<String>,
    /// The environment variables a key may come from, the first one set
    /// winning. The program reads them; this crate never does.
    #[serde(default)]
    pub key_env: Vec<String>,
    /// The environment variables where the host's address may come from, the
    /// first one set winning. A local host's address is the person's to set.
    #[serde(default)]
    pub base_env: Vec<String>,
    /// What the host states about itself.
    pub quirks: Quirks,
    /// How long a host on the device keeps a model loaded after a call, in
    /// the host's own words for a time, such as Ollama's `30m`. None leaves
    /// the host's own default, and the request carries no field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<String>,
    /// Where the host says how many tokens its model reads as it runs, when
    /// it says; none for a host whose model reads more than a run sends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_from: Option<ContextFrom>,
}

/// Why a profile was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadProfile {
    /// The profile states no name.
    NoName,
    /// The profile states no base URL.
    NoBase,
    /// The text is not a profile.
    NotAProfile(String),
}

impl Profile {
    /// The profile a file states.
    ///
    /// # Errors
    ///
    /// [`BadProfile`] when the text is not a profile, or names no host or no
    /// place to reach it.
    pub fn from_json(text: &str) -> Result<Profile, BadProfile> {
        let profile: Profile = serde_json::from_str(text)
            .map_err(|err| BadProfile::NotAProfile(format!("a profile's JSON: {err}")))?;
        profile.check()?;
        Ok(profile)
    }

    /// The profile as JSON, for a picker or a test.
    ///
    /// # Errors
    ///
    /// Words for a profile the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("a profile as JSON: {err}"))
    }

    /// Whether the profile names its host and where to reach it.
    ///
    /// # Errors
    ///
    /// [`BadProfile::NoName`] or [`BadProfile::NoBase`].
    pub fn check(&self) -> Result<(), BadProfile> {
        if self.name.trim().is_empty() {
            return Err(BadProfile::NoName);
        }
        if self.base_url.trim().is_empty() {
            return Err(BadProfile::NoBase);
        }
        Ok(())
    }
}
