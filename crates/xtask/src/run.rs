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
/// a program ([`Machine::program`]).
#[must_use]
pub fn command(name: &str) -> Command {
    Command::new(Machine::this().program(name))
}

/// What runs a script whose first line is `first`: the program its `#!`
/// line names, by its name alone, and the words the line gives it before
/// the script's path; or the `sh` every script may assume when it has none.
/// `#!/usr/bin/env bash` names `bash`, and `#!/usr/bin/env -S bash -e`
/// names `bash` given `-e`. An `env` line with any other option or a
/// variable is run by `env` itself, with all its words, as the system
/// would run it.
fn shebang(first: &str) -> (String, Vec<String>) {
    let words: Vec<&str> = first
        .strip_prefix("#!")
        .map(|line| line.split_whitespace().collect())
        .unwrap_or_default();
    let Some((path, rest)) = words.split_first() else {
        return (String::from("sh"), Vec::new());
    };
    let plain = |word: &&str| !word.starts_with('-') && !word.contains('=');
    let run: &[&str] = match (path.rsplit('/').next(), rest) {
        (Some("env"), ["-S", tail @ ..]) if tail.first().is_some_and(plain) => tail,
        (Some("env"), [first, ..]) if plain(first) => rest,
        _ => &words,
    };
    let Some((program, given)) = run.split_first() else {
        return (String::from("sh"), Vec::new());
    };
    (
        program.rsplit('/').next().unwrap_or(program).to_owned(),
        given.iter().map(|&word| word.to_owned()).collect(),
    )
}

/// The program that runs a script whose first line is `first`, by its name
/// ([`shebang`]).
#[must_use]
pub fn interpreter(first: &str) -> String {
    shebang(first).0
}

/// The words a script's first line `first` gives its program before the
/// script's path ([`shebang`]).
#[must_use]
pub fn arguments(first: &str) -> Vec<String> {
    shebang(first).1
}

/// A command that runs the script at `path`, a file of the tree, with the
/// program its first line names, found as any program is, and the words
/// that line gives it.
pub fn script(path: &str) -> io::Result<Command> {
    let text = std::fs::read_to_string(path)?;
    let first = text.lines().next().unwrap_or_default();
    let mut command = command(&interpreter(first));
    command.args(arguments(first)).arg(path);
    Ok(command)
}

/// Runs `words` in the current folder and gives its status. A program that
/// cannot start is a failure with a sentence naming it.
pub fn status(words: &[&str]) -> Result<ExitStatus, Failed> {
    let (program, rest) = words
        .split_first()
        .ok_or_else(|| Failed::new("xtask: a command needs a program", 1))?;
    command(program)
        .args(rest)
        .status()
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
    let output = command(program)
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
    command(program)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

/// Whether a cargo subcommand answers.
#[must_use]
pub fn have_cargo(subcommand: &str) -> bool {
    command("cargo")
        .args([subcommand, "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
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

    /// A `#!` line's words after the program are given to it, and the
    /// forms of `env` that name a program are read as that program; any
    /// other `env` line is run by `env`, with all its words.
    #[test]
    fn a_scripts_first_line_gives_its_program_its_words() {
        let read = |first| {
            let (program, given) = shebang(first);
            (program, given.join(" "))
        };
        assert_eq!(
            [
                read("#!/bin/sh -e"),
                read("#!/usr/bin/env bash"),
                read("#!/usr/bin/env bash -eu"),
                read("#!/usr/bin/env -S bash -e"),
                read("#!/usr/bin/env -i PATH=/x bash"),
                read("#!/usr/bin/env"),
                read("#!"),
            ],
            [
                (String::from("sh"), String::from("-e")),
                (String::from("bash"), String::new()),
                (String::from("bash"), String::from("-eu")),
                (String::from("bash"), String::from("-e")),
                (String::from("env"), String::from("-i PATH=/x bash")),
                (String::from("env"), String::new()),
                (String::from("sh"), String::new()),
            ]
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
