// SPDX-License-Identifier: LicenseRef-Proprietary
//! Trying the knowledge index by hand:
//! `cargo xtask knowledge QUESTION... [--most N] [--data DIR]`. It asks the
//! lexical index over Thread Flow's own words one question, with no model,
//! and prints each hit's rank, score, document, line range and lines. The
//! server holds the words and the index's wiring, so this runs the server's
//! `try_knowledge` example and stays free of the server itself, as
//! `cargo xtask migrate` does.

use crate::run::{self, Failed};

/// The usage of `cargo xtask knowledge`.
pub const USAGE: &str = "usage: cargo xtask knowledge QUESTION... [--most N] [--data DIR]";

/// Runs `cargo xtask knowledge`.
pub fn knowledge(args: &[String]) -> Result<(), Failed> {
    if args.is_empty() {
        return Err(Failed::new(
            format!("xtask knowledge: a question is needed\n{USAGE}"),
            2,
        ));
    }
    std::env::set_current_dir(crate::live::root())
        .map_err(|err| Failed::new(format!("xtask knowledge: the repo: {err}"), 1))?;
    let mut command = vec![
        "cargo",
        "run",
        "--quiet",
        "-p",
        "thread-flow-server",
        "--example",
        "try_knowledge",
        "--",
    ];
    command.extend(args.iter().map(String::as_str));
    run::run(&command)
}
