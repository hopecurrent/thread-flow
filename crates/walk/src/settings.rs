// SPDX-License-Identifier: LicenseRef-Proprietary
//! The command's settings, kept as one file of data (`WALK-model`): the
//! model, its measured price, and every cap. Nothing else in this crate
//! names a model or a number of tokens.

use serde::Deserialize;
use thread_flow_inference::Price;

/// The kept settings, as JSON.
pub const KEPT: &str = include_str!("settings.json");

/// The command's settings.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The inference profile the model is reached through.
    pub profile: String,
    /// The model's id at that host.
    pub model: String,
    /// The measured price, in dollars for a million tokens, used when a
    /// reply states no cost.
    pub price: Price,
    /// The variable that may name another address for the host, for a
    /// stand-in of the model's wire.
    pub base_env: String,
    /// The most tokens the model may answer with.
    pub output_tokens: u32,
    /// The most bytes of a person's answer that go to the model.
    pub answer_bytes: usize,
    /// The most bytes the prompt and what is handed beside it may hold.
    pub prompt_bytes: usize,
    /// How many times one call is tried when the host asks to be tried again.
    pub tries: u32,
    /// The longest one request may take, in seconds.
    pub seconds: u64,
}

impl Settings {
    /// The settings a text states.
    ///
    /// # Errors
    ///
    /// Words for text that is not the settings.
    pub fn from_json(text: &str) -> Result<Settings, String> {
        serde_json::from_str(text).map_err(|err| format!("the settings: {err}"))
    }

    /// The kept settings.
    ///
    /// # Errors
    ///
    /// Words for a kept file that does not read, which a test catches.
    pub fn kept() -> Result<Settings, String> {
        Settings::from_json(KEPT)
    }
}
