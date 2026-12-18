// SPDX-License-Identifier: LicenseRef-Proprietary
//! The rubric's ten questions about Thread Flow, asked of a model:
//! `cargo xtask questions [--model PROVIDER/MODEL] [--mode none|look-up]...`.
//! Each question is asked through the program's own run loop and model door
//! with no retrieval and with the `look-up` tool, each answer is graded with
//! no model, and a table of the scores is printed
//! (`design/notes/2026-12-18-working-memory.md`, part 6). The server holds
//! the loop and the door, so this runs the server's `ask_the_ten` example,
//! as `cargo xtask knowledge` runs `try_knowledge`. It needs the model
//! running and reachable, so no test runs it.

use crate::run::{self, Failed};

/// The usage of `cargo xtask questions`.
pub const USAGE: &str =
    "usage: cargo xtask questions [--model PROVIDER/MODEL] [--mode none|look-up]...
Asks the rubric's ten questions about Thread Flow through the program's own
run loop, with no retrieval (none) and with the look-up tool (look-up), grades
each answer with no model, and prints a table. The model defaults to
ollama/gpt-oss:20b. It needs that model running and reachable, so it is part
of no test run.";

/// Runs `cargo xtask questions`.
pub fn questions(args: &[String]) -> Result<(), Failed> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    std::env::set_current_dir(crate::live::root())
        .map_err(|err| Failed::new(format!("xtask questions: the repo: {err}"), 1))?;
    let mut command = vec![
        "cargo",
        "run",
        "--quiet",
        "-p",
        "thread-flow-server",
        "--example",
        "ask_the_ten",
        "--",
    ];
    command.extend(args.iter().map(String::as_str));
    run::run(&command)
}
