// SPDX-License-Identifier: LicenseRef-Proprietary
//! The command, apart from its process: the record's text in, the record's
//! text out (`WALK-command`). The transport and the environment are handed
//! in, so a test hands in a recording and no key.

use crate::settings::Settings;
use crate::walk::Walk;
use serde_json::Value;
use std::sync::Arc;
use thread_flow_inference::{Adapters, Wire, profiles};

/// Whether `path` is a file on this device.
fn is_file(path: &str) -> bool {
    std::fs::metadata(path).is_ok_and(|found| found.is_file())
}

/// The JSON `text` holds, or words that name `what` it was.
fn json(text: &str, what: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|err| format!("{what} is not JSON: {err}"))
}

/// Runs the command once with `settings`: `input` is the record, `args` may
/// name a job's file first, `env` reads the environment, and `wire` carries
/// a call to the model. Answers the record to print, on one line.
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
    let job = match args.first() {
        None => None,
        Some(file) => {
            let text = std::fs::read_to_string(file)
                .map_err(|err| format!("the job's file {file}: {err}"))?;
            Some(json(&text, "the job's file")?)
        }
    };
    let record = json(input, "the record on standard input")?;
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
    let walk = Walk {
        settings,
        providers: &adapters,
        no_key,
        is_file: &is_file,
        job: job.as_ref(),
    };
    Ok(walk.run(record).await?.to_string())
}
