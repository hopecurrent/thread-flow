// SPDX-License-Identifier: LicenseRef-Proprietary
//! xtask: thread-flow's tooling as Rust commands. The
//! build and the tests of each part, the lint, and the full run, each one
//! command: `cargo xtask build`, `cargo xtask test`, `cargo xtask lint`,
//! `cargo xtask check`. `cargo xtask setup` installs what the lint needs. The full run leaves one JUnit record per run, as the
//! shell scripts used to. `cargo xtask live` runs one hub from this worktree, and `cargo xtask app`
//! the app over one. `cargo xtask stol` fetches the `stol` binary at the pin.
//! `cargo xtask knowledge` asks the knowledge index one question by hand, and
//! `cargo xtask questions` asks a model the rubric's ten questions.

mod archive;
mod build;
mod check;
mod keep;
mod knowledge;
mod lint;
mod live;
mod machine;
mod migrate;
/// The pin and the binary's path, as the server reads them: its own module.
#[path = "../../server/src/stol.rs"]
mod pin;
mod questions;
mod record;
mod release;
mod run;
mod setup;
mod stol;
mod story;

use std::process::ExitCode;

/// The usage printed when no command is named.
const USAGE: &str = "usage: cargo xtask build|test|lint|setup [--check]|check [--fast] [--mutation-only] [--allow-skip TOOL]...|live|app|stol|migrate|knowledge|questions|keep-dump|keep-tape|story|release ...";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("build") => build::build(&args[1..]),
        Some("test") => build::test(&args[1..]),
        Some("lint") => lint::lint(&args[1..]),
        Some("setup") => setup::setup(&args[1..]),
        Some("check") => check::check(&args[1..]),
        Some("live") => live::live(&args[1..]),
        Some("app") => live::app(&args[1..]),
        Some("keep-dump") => keep::keep(&args[1..]),
        Some("keep-tape") => keep::keep_tape(&args[1..]),
        Some("story") => story::story(&args[1..]),
        Some("release") => release::release(&args[1..]),
        Some("migrate") => migrate::migrate(&args[1..]),
        Some("knowledge") => knowledge::knowledge(&args[1..]),
        Some("questions") => questions::questions(&args[1..]),
        Some("stol") => stol::stol(&args[1..]),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(failed) => {
            eprintln!("{}", failed.message);
            ExitCode::from(failed.code)
        }
    }
}
