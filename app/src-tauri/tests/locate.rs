// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What the shell tells the core it links, for each place the shell may run.

use std::path::{Path, PathBuf};
use thread_flow_shell_lib::locate::core_args;

fn no_env(_name: &str) -> Option<String> {
    None
}

fn manifest() -> PathBuf {
    PathBuf::from("/src/app/src-tauri")
}

/// The arguments a trace build adds when the setting names no level.
fn with_trace(mut args: Vec<&str>) -> Vec<String> {
    if cfg!(feature = "trace") {
        args.extend(["--log", "info"]);
    }
    args.into_iter().map(String::from).collect()
}

/// The word after `flag` in `args`.
fn after(args: &[String], flag: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == flag)?;
    args.get(at + 1).cloned()
}

#[cfg(unix)]
#[test]
fn a_shell_in_the_source_trees_target_names_the_sandbox() {
    let args = core_args(
        &no_env,
        Some(Path::new("/src/target/debug/thread-flow-shell")),
        &manifest(),
        &|_| true,
    );
    assert!(
        after(&args, "--sandbox").is_some_and(|path| path.ends_with("sandbox-runtime/dist/cli.js"))
    );
}

#[test]
fn an_installed_shell_names_no_sandbox() {
    let args = core_args(
        &no_env,
        Some(Path::new(
            "/Applications/thread-flow.app/Contents/MacOS/thread-flow-shell",
        )),
        &manifest(),
        &|_| true,
    );
    assert_eq!(args, with_trace(Vec::new()));
}

#[test]
fn no_sandbox_is_named_where_its_runtime_is_not_installed() {
    let args = core_args(
        &no_env,
        Some(Path::new("/src/target/debug/thread-flow-shell")),
        &manifest(),
        &|_| false,
    );
    assert!(!args.iter().any(|arg| arg == "--sandbox"));
}

#[test]
fn a_shell_that_cannot_name_itself_names_no_sandbox() {
    let args = core_args(&no_env, None, &manifest(), &|_| true);
    assert!(!args.iter().any(|arg| arg == "--sandbox"));
}

#[test]
fn the_data_folder_comes_from_the_environment() {
    let env = |name: &str| (name == "THREAD_FLOW_DATA").then(|| String::from("/some/data"));
    let args = core_args(&env, None, &manifest(), &|_| false);
    assert_eq!(after(&args, "--data").as_deref(), Some("/some/data"));
}

#[test]
fn the_working_folder_comes_from_the_environment() {
    let env = |name: &str| (name == "THREAD_FLOW_FOLDER").then(|| String::from("/some/work"));
    let args = core_args(&env, None, &manifest(), &|_| false);
    assert_eq!(after(&args, "--folder").as_deref(), Some("/some/work"));
}

#[test]
fn an_empty_name_in_the_environment_counts_as_none() {
    let args = core_args(&|_| Some(String::new()), None, &manifest(), &|_| false);
    assert!(args.is_empty());
}

#[test]
fn a_trace_level_in_the_setting_is_the_cores_verbose() {
    let env = |name: &str| (name == "THREAD_FLOW_LOG").then(|| String::from("trace"));
    let args = core_args(&env, None, &manifest(), &|_| false);
    assert_eq!(after(&args, "--log").as_deref(), Some("verbose"));
}

#[test]
fn network_logging_comes_from_the_environment() {
    let env = |name: &str| (name == "THREAD_FLOW_NETWORK").then(|| String::from("1"));
    let args = core_args(&env, None, &manifest(), &|_| false);
    assert!(args.iter().any(|arg| arg == "--network"));
}

#[test]
fn a_trace_build_asks_the_core_for_its_events() {
    let args = core_args(&no_env, None, &manifest(), &|_| false);
    let asked = args.windows(2).any(|pair| pair == ["--log", "info"]);
    assert_eq!(
        asked,
        cfg!(feature = "trace"),
        "the trace feature decides the default"
    );
}

#[test]
fn a_tape_comes_from_the_environment() {
    let env = |name: &str| (name == "THREAD_FLOW_TAPE").then(|| String::from("1"));
    let args = core_args(&env, None, &manifest(), &|_| false);
    assert!(args.iter().any(|arg| arg == "--tape"));
}
