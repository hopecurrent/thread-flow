// SPDX-License-Identifier: LicenseRef-Proprietary
//! Running a command, and the failure a task hands back.

use std::io;
use std::process::{Command, ExitStatus};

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

/// Runs `words` in the current folder and gives its status. A program that
/// cannot start is a failure with a sentence naming it.
pub fn status(words: &[&str]) -> Result<ExitStatus, Failed> {
    let (program, rest) = words
        .split_first()
        .ok_or_else(|| Failed::new("xtask: a command needs a program", 1))?;
    Command::new(program)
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
    let output = Command::new(program)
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
    Command::new(program)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// Whether a cargo subcommand answers.
#[must_use]
pub fn have_cargo(subcommand: &str) -> bool {
    Command::new("cargo")
        .args([subcommand, "--version"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}
