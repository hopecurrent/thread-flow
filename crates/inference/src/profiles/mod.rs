// SPDX-License-Identifier: LicenseRef-Proprietary
//! The hosts thread-flow knows, one small file each. A
//! local host states its default address, which the person changes.
//!
//! A host that departs from the wire in some other way gets its own file here,
//! and the base profile stays small.

use crate::profile::{BadProfile, Profile};

/// OpenRouter, which takes the serving preferences and the schema.
pub const OPENROUTER: &str = include_str!("openrouter.json");

/// `llama.cpp`'s server, which is local and takes a schema.
pub const LLAMACPP: &str = include_str!("llamacpp.json");

/// Ollama, which is local and takes a schema on its OpenAI-compatible wire.
/// A call that states no reasoning effort is sent `low` in
/// `reasoning_effort`, the field its OpenAI compatibility page names. Measured
/// on 2026-12-18, `gpt-oss:20b` answered a summary job in about a second at
/// low effort, and in a median of about ten at its default, once with no
/// answer.
pub const OLLAMA: &str = include_str!("ollama.json");

/// OpenRouter's typed decisions, which answers questions with probabilities.
pub const OPENROUTER_DECISIONS: &str = include_str!("openrouter-decisions.json");

/// Every profile this crate ships, in the order a picker shows them.
///
/// # Errors
///
/// Words for a file that is not a profile, which a test catches and a person
/// never sees.
pub fn all() -> Result<Vec<Profile>, BadProfile> {
    [OPENROUTER, LLAMACPP, OLLAMA, OPENROUTER_DECISIONS]
        .iter()
        .map(|text| Profile::from_json(text))
        .collect()
}

/// The profiles with the addresses and the keys the environment names: for
/// each, the first of its variables that is set wins. `env` is the person's
/// environment, which this crate reads through the caller and never itself.
#[must_use]
pub fn resolved(profiles: Vec<Profile>, env: &dyn Fn(&str) -> Option<String>) -> Vec<Profile> {
    profiles
        .into_iter()
        .map(|mut profile| {
            if let Some(base) = first(&profile.base_env, env) {
                profile.base_url = base;
            }
            profile
        })
        .collect()
}

/// The keys the environment holds for `profiles`.
#[must_use]
pub fn keys(
    profiles: &[Profile],
    env: &dyn Fn(&str) -> Option<String>,
) -> std::collections::BTreeMap<String, String> {
    profiles
        .iter()
        .filter_map(|profile| {
            let key = first(&profile.key_env, env)?;
            Some((profile.name.clone(), key))
        })
        .collect()
}

/// The first of `names` that the environment sets and leaves not empty.
fn first(names: &[String], env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    names
        .iter()
        .find_map(|name| env(name).filter(|value| !value.is_empty()))
}
