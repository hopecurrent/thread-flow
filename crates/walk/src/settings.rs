// SPDX-License-Identifier: LicenseRef-Proprietary
//! The command's settings, kept as one file of data (`WALK-model`): the
//! model, its measured price, and every cap. Nothing else in this crate
//! names a model or a number of tokens.

use crate::find::Bounds;
use serde::Deserialize;
use thread_flow_inference::{Price, Reasoning};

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
    /// The variable that names the person's home folder.
    pub home_env: String,
    /// The variable that may list the folders Thread Flow works in, as a
    /// search path lists folders.
    pub folders_env: String,
    /// The most tokens the model may answer with.
    pub output_tokens: u32,
    /// How much the model is asked to reason before it answers; none stated
    /// leaves the host's default.
    pub reasoning: Option<Reasoning>,
    /// Whether the host is asked for one JSON object by its JSON mode.
    pub json_object: bool,
    /// The most calls one run makes: one that reads what the person typed,
    /// and one that picks among what code found where they said.
    pub calls: u64,
    /// How many times in a row one thing may be asked for and not given
    /// before the walk stops asking. The words of a reprompt differ for 3;
    /// a higher number repeats the second's.
    pub misses: u64,
    /// The most bytes of a person's answer, or statement, that go to the
    /// model.
    pub answer_bytes: usize,
    /// How far code looks for the paths an answer could mean.
    pub search: Bounds,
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
