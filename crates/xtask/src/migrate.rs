// SPDX-License-Identifier: LicenseRef-Proprietary
//! Migrating ahead of time: `cargo xtask migrate [--data DIR]... [--plan]`.
//! It brings every thread-flow data folder on this desk forward to the
//! store's newest shape, each keeping a copy of its store as it was, as
//! Rails's `db:migrate` does for a database. thread-flow does the same by
//! itself when it opens an older store; this does it before. Without `--data` it
//! finds the folders itself: the live instance's, every named instance's,
//! and the app's own; a folder with no store is left alone.

use crate::machine::Machine;
use crate::run::{self, Failed};
use std::path::{Path, PathBuf};

/// The usage of `cargo xtask migrate`.
pub const USAGE: &str = "usage: cargo xtask migrate [--data DIR]... [--plan]";

/// Every data folder under `home` that holds a store: `thread-flow-data`,
/// each `thread-flow-data-NAME`, and the app's own on `machine`, in that
/// order.
#[must_use]
pub fn data_folders(home: &Path, machine: &Machine) -> Vec<PathBuf> {
    let mut named: Vec<PathBuf> = std::fs::read_dir(home)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("thread-flow-data-"))
                })
                .collect()
        })
        .unwrap_or_default();
    named.sort();
    std::iter::once(home.join("thread-flow-data"))
        .chain(named)
        .chain(machine.app_data(home, &|name| std::env::var_os(name)))
        .filter(|folder| folder.join("thread-flow.sqlite").is_file())
        .collect()
}

/// Runs `cargo xtask migrate`.
pub fn migrate(args: &[String]) -> Result<(), Failed> {
    let refuse = |why: &str| Failed::new(format!("xtask migrate: {why}\n{USAGE}"), 2);
    let mut plan = false;
    let mut named = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--plan" => plan = true,
            "--data" => named.push(PathBuf::from(
                words
                    .next()
                    .ok_or_else(|| refuse("--data needs a folder"))?,
            )),
            other => return Err(refuse(&format!("no option '{other}'"))),
        }
    }
    let home = crate::live::home("migrate")?;
    let machine = Machine::this().map_err(|unhandled| Failed::new(unhandled.to_string(), 2))?;
    let folders = if named.is_empty() {
        data_folders(&home, &machine)
    } else {
        named
    };
    println!("== migrate {} data folder(s)", folders.len());
    for folder in &folders {
        println!("   thread-flow-hub --data {} --migrate", folder.display());
    }
    if plan || folders.is_empty() {
        return Ok(());
    }
    std::env::set_current_dir(crate::live::root())
        .map_err(|err| Failed::new(format!("xtask migrate: the repo: {err}"), 1))?;
    run::run(&["cargo", "build", "--quiet", "-p", "thread-flow-server"])?;
    let hub = crate::live::built(&crate::live::root(), "thread-flow-hub")?;
    let hub = hub.display().to_string();
    for folder in &folders {
        let folder = folder.display().to_string();
        run::run(&[&hub, "--data", &folder, "--migrate"])?;
    }
    Ok(())
}
