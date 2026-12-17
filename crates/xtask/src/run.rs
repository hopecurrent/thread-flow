// SPDX-License-Identifier: LicenseRef-Proprietary
//! Running a command, and the failure a task hands back.

use crate::machine::Machine;
use std::io;
use std::process::{Command, ExitStatus, Stdio};

/// A task's failure: the message to print and the status to exit with.
#[derive(Debug, Clone)]
pub struct Failed {
    /// The message to print.
    pub message: String,
    /// The status to exit with.
    pub code: u8,
}

impl Failed {
    /// A failure with `message` and `code`.
    pub fn new(message: impl Into<String>, code: u8) -> Failed {
        Failed {
            message: message.into(),
            code,
        }
    }
}

/// A command that starts the program `name`, found as this machine finds
/// a program ([`Machine::program`]). A system xtask does not know is an
/// error.
pub fn command(name: &str) -> io::Result<Command> {
    let machine = Machine::this().map_err(io::Error::other)?;
    Ok(Command::new(machine.program(name)))
}

/// The program that runs a script whose first line is `first`: the one its
/// `#!` line names, by its name alone, or the `sh` every script may assume
/// when it has none. `#!/usr/bin/env bash` names `bash`.
#[must_use]
pub fn interpreter(first: &str) -> String {
    let named = first
        .strip_prefix("#!")
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .unwrap_or_default();
    let program = match named.as_slice() {
        [env, name, ..] if env.rsplit('/').next() == Some("env") => name,
        [path, ..] => path.rsplit('/').next().unwrap_or(path),
        [] => "sh",
    };
    program.to_owned()
}

/// A command that runs the script at `path`, a file of the tree, with the
/// program its first line names, found as any program is.
pub fn script(path: &str) -> io::Result<Command> {
    let text = std::fs::read_to_string(path)?;
    let mut command = command(&interpreter(text.lines().next().unwrap_or_default()))?;
    command.arg(path);
    Ok(command)
}

/// Runs `words` in the current folder and gives its status. A program that
/// cannot start is a failure with a sentence naming it.
pub fn status(words: &[&str]) -> Result<ExitStatus, Failed> {
    let (program, rest) = words
        .split_first()
        .ok_or_else(|| Failed::new("xtask: a command needs a program", 1))?;
    command(program)
        .and_then(|mut command| command.args(rest).status())
        .map_err(|err| Failed::new(format!("{program}: {err}"), 1))
}

/// Runs `words` and fails when its status is not success.
pub fn run(words: &[&str]) -> Result<(), Failed> {
    let status = status(words)?;
    if status.success() {
        Ok(())
    } else {
        Err(Failed::new(
            format!("{} failed", words.first().copied().unwrap_or("a command")),
            status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(1),
        ))
    }
}

/// Runs `words` with its output and error captured, and gives the status and
/// the text. A program that cannot start is an error.
pub fn capture(words: &[&str]) -> io::Result<(ExitStatus, String)> {
    capture_with(words, &[])
}

/// Runs `words` as [`capture`] does, with `CI=1` in its environment.
pub fn capture_in_ci(words: &[&str]) -> io::Result<(ExitStatus, String)> {
    capture_with(words, &[("CI", "1")])
}

/// Runs `words` with `env` added to its environment, its output and error
/// captured together.
fn capture_with(words: &[&str], env: &[(&str, &str)]) -> io::Result<(ExitStatus, String)> {
    let (program, rest) = words
        .split_first()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a command needs a program"))?;
    let output = command(program)?
        .args(rest)
        .envs(env.iter().copied())
        .output()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok((output.status, text))
}

/// Whether `program` is on the PATH.
#[must_use]
pub fn have(program: &str) -> bool {
    command(program).is_ok_and(|mut command| {
        command
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    })
}

/// Whether a cargo subcommand answers.
#[must_use]
pub fn have_cargo(subcommand: &str) -> bool {
    command("cargo").is_ok_and(|mut command| {
        command
            .args([subcommand, "--version"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `design/notes/2026-12-17-every-system.md`, "the program that runs a
    /// line": a script runs with the program its first line names, by name.
    #[test]
    fn a_script_runs_with_the_program_its_first_line_names() {
        assert_eq!(
            [
                interpreter("#!/bin/sh"),
                interpreter("#!/bin/bash"),
                interpreter("#!/usr/bin/env bash"),
                interpreter("#! /bin/sh -e"),
            ],
            ["sh", "bash", "bash", "sh"]
        );
    }

    /// A script with no `#!` line runs with `sh`.
    #[test]
    fn a_script_with_no_first_line_of_its_own_runs_with_sh() {
        assert_eq!(
            [interpreter("# SPDX-License-Identifier: X"), interpreter("")],
            ["sh", "sh"]
        );
    }
}
