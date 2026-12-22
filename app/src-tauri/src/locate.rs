// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the shell tells the core it links, as the hub's own command line
//! words, so one reader of options serves both apps. Pure: the environment
//! and the disk are handed in, so a test can say what is there.

use crate::one_system::{self, ScriptSandbox};
use std::path::{Path, PathBuf};

/// The core's `--log` word for the shell's `THREAD_FLOW_LOG`; `verbose`,
/// `debug`, and `trace` all mean the core's `verbose`, since a word the
/// core does not know would stop it. A build with `trace` asks for `info`
/// when the setting names no level; a word that names no level leaves the
/// core's own default.
fn core_log(word: Option<&str>) -> Option<&'static str> {
    match word {
        Some("error") => Some("error"),
        Some("warn") => Some("warn"),
        Some("info") => Some("info"),
        Some("verbose" | "debug" | "trace") => Some("verbose"),
        Some(_) => None,
        None => cfg!(feature = "trace").then_some("info"),
    }
}

/// The words that start the core in the shell, from the environment.
///
/// A developer's build is a shell that runs from the source tree's own
/// `target/` folder. Its card scripts run in the sandbox runtime the source
/// tree installed, where this system runs it (`one_system`); an installed
/// app carries none yet, and its core then refuses scripts.
///
/// `THREAD_FLOW_DATA`, `THREAD_FLOW_FOLDER`, `THREAD_FLOW_LOG`,
/// `THREAD_FLOW_NETWORK`, `THREAD_FLOW_TAPE` and
/// `THREAD_FLOW_RECORD_CONTEXT` set the data folder, the
/// working folder, the log's level, whether the log holds network accesses,
/// whether the core keeps a tape, and the folder the core records the model
/// boundary in. The model comes from
/// `THREAD_FLOW_MODEL`, which the options' reader takes itself.
#[must_use]
pub fn core_args(
    env: &dyn Fn(&str) -> Option<String>,
    shell: Option<&Path>,
    manifest: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Vec<String> {
    let developers = manifest
        .parent()
        .and_then(Path::parent)
        .is_some_and(|root| shell.is_some_and(|shell| shell.starts_with(root.join("target"))));
    let runtime = [
        "..",
        "node_modules",
        "@anthropic-ai",
        "sandbox-runtime",
        "dist",
        "cli.js",
    ]
    .iter()
    .fold(manifest.to_path_buf(), |path, part| path.join(part));
    let mut args = Vec::new();
    if one_system::SCRIPT_SANDBOX == ScriptSandbox::Runtime && developers && exists(&runtime) {
        args.extend([String::from("--sandbox"), runtime.display().to_string()]);
        // A folder's gate may be cargo's, and the sandbox closes the home
        // its toolchain is in.
        let home = env("HOME").map(PathBuf::from);
        let toolchain = home
            .iter()
            .flat_map(|home| [".cargo", ".rustup"].map(|dir| home.join(dir)));
        for dir in toolchain.filter(|dir| exists(dir)) {
            args.extend([String::from("--script-read"), dir.display().to_string()]);
        }
    }
    if let Some(data) = env("THREAD_FLOW_DATA").filter(|path| !path.is_empty()) {
        args.extend([String::from("--data"), data]);
    }
    if let Some(folder) = env("THREAD_FLOW_FOLDER").filter(|path| !path.is_empty()) {
        args.extend([String::from("--folder"), folder]);
    }
    if let Some(log) = core_log(env("THREAD_FLOW_LOG").as_deref()) {
        args.extend([String::from("--log"), String::from(log)]);
    }
    if env("THREAD_FLOW_NETWORK").is_some_and(|on| on == "1" || on == "true") {
        args.push(String::from("--network"));
    }
    if env("THREAD_FLOW_TAPE").is_some_and(|on| on == "1" || on == "true") {
        args.push(String::from("--tape"));
    }
    if let Some(record_context) = env("THREAD_FLOW_RECORD_CONTEXT").filter(|path| !path.is_empty())
    {
        args.extend([String::from("--record-context"), record_context]);
    }
    args
}
