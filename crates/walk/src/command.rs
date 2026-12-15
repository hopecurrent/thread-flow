// SPDX-License-Identifier: LicenseRef-Proprietary
//! The command, apart from its process: the record's text in, the record's
//! text out (`WALK-command`). The transport and the environment are handed
//! in, so a test hands in a recording and no key.

use crate::find::Places;
use crate::job;
use crate::settings::Settings;
use crate::walk::Walk;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use thread_flow_inference::{Adapters, Wire, profiles};

/// Runs the command once with `settings`: `input` is the record, `args` may
/// name the jobs' folder first, `env` reads the environment, and `wire`
/// carries a call to the model. Answers the record to print, on one line.
///
/// # Errors
///
/// Why the command cannot work, in one line for its standard error.
pub async fn run(
    settings: &Settings,
    input: &str,
    args: &[String],
    env: &dyn Fn(&str) -> Option<String>,
    wire: Arc<dyn Wire>,
) -> Result<String, String> {
    let jobs = match args.first() {
        None => Vec::new(),
        Some(folder) => job::jobs(folder)?,
    };
    let record: Value = serde_json::from_str(input)
        .map_err(|err| format!("the record on standard input is not JSON: {err}"))?;
    let mut profile = profiles::all()
        .unwrap_or_default()
        .into_iter()
        .find(|profile| profile.name == settings.profile)
        .ok_or_else(|| format!("the settings name no profile: {}", settings.profile))?;
    profile.base_env = vec![settings.base_env.clone()];
    let variable = profile.key_env.join(" or ");
    let reached = profiles::resolved(vec![profile], env);
    let keys = profiles::keys(&reached, env);
    let no_key = keys.is_empty().then_some(variable.as_str());
    let adapters = Adapters::new(wire, reached, keys);
    let absolute = |folder: &PathBuf| folder.is_absolute();
    let places = Places {
        home: env(&settings.home_env).map(PathBuf::from).filter(absolute),
        folders: env(&settings.folders_env)
            .map(|folders| std::env::split_paths(&folders).filter(absolute).collect())
            .unwrap_or_default(),
    };
    let walk = Walk {
        settings,
        providers: &adapters,
        no_key,
        places: &places,
        jobs: &jobs,
    };
    Ok(walk.run(record).await?.to_string())
}
