// SPDX-License-Identifier: LicenseRef-Proprietary
//! The build and the tests of each part, in order:
//! `cargo xtask build [--plan] [PART...]` and `cargo xtask test [--plan]
//! [PART...]`. Named parts keep the script's order, not the caller's.

use crate::run::{self, Failed};

/// The bundle's settings, relative to `app`: on top of `tauri.conf.json`,
/// for `cargo xtask build shell` alone, so a plain build makes no bundle.
const BUNDLE_CONFIG: &str = "src-tauri/tauri.bundle.conf.json";

/// The parts, in the order they build.
pub const PARTS: [&str; 15] = [
    "packages",
    "domain",
    "cli",
    "server",
    "rubric",
    "protocol",
    "inference",
    "walk",
    "channels",
    "ports",
    "persistence",
    "service",
    "testkit",
    "screens",
    "shell",
];

/// Builds the named parts, or every part in order.
pub fn build(args: &[String]) -> Result<(), Failed> {
    go(args, false)
}

/// Tests the named parts, or every part in order.
pub fn test(args: &[String]) -> Result<(), Failed> {
    go(args, true)
}

/// The command that builds or tests one part, or `None` when the part has no
/// tests of its own.
fn command(testing: bool, part: &str) -> Option<Vec<&'static str>> {
    match (testing, part) {
        (false, "packages") => Some(vec!["npm", "--prefix", "app", "ci", "--ignore-scripts"]),
        (false, "domain") => Some(vec!["cargo", "build", "-p", "thread-flow-domain"]),
        (false, "cli") => Some(vec!["cargo", "build", "-p", "thread-flow-cli"]),
        (false, "server") => Some(vec!["cargo", "build", "-p", "thread-flow-server"]),
        (false, "rubric") => Some(vec!["cargo", "build", "-p", "thread-flow-rubric"]),
        (false, "protocol") => Some(vec!["cargo", "build", "-p", "thread-flow-protocol"]),
        (false, "inference") => Some(vec!["cargo", "build", "-p", "thread-flow-inference"]),
        (false, "walk") => Some(vec!["cargo", "build", "-p", "thread-flow-walk"]),
        (false, "channels") => Some(vec!["cargo", "build", "-p", "thread-flow-channels"]),
        (false, "ports") => Some(vec!["cargo", "build", "-p", "thread-flow-ports"]),
        (false, "persistence") => Some(vec!["cargo", "build", "-p", "thread-flow-persistence"]),
        (false, "service") => Some(vec!["cargo", "build", "-p", "thread-flow-service"]),
        (false, "testkit") => Some(vec!["cargo", "build", "-p", "thread-flow-testkit"]),
        (false, "screens") => Some(vec![
            "npm", "--prefix", "app", "run", "build", "-w", "screens",
        ]),
        (false, "shell") => Some(vec![
            "npm",
            "--prefix",
            "app",
            "run",
            "tauri",
            "--",
            "build",
            "--debug",
            "--config",
            BUNDLE_CONFIG,
        ]),
        (true, "domain") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-domain",
            "--all-targets",
        ]),
        (true, "cli") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-cli",
            "--all-targets",
        ]),
        (true, "server") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-server",
            "--all-targets",
        ]),
        (true, "rubric") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-rubric",
            "--all-targets",
        ]),
        (true, "protocol") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-protocol",
            "--all-targets",
        ]),
        (true, "inference") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-inference",
            "--all-targets",
        ]),
        (true, "walk") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-walk",
            "--all-targets",
        ]),
        (true, "channels") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-channels",
            "--all-targets",
        ]),
        (true, "ports") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-ports",
            "--all-targets",
        ]),
        (true, "persistence") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-persistence",
            "--all-targets",
        ]),
        (true, "service") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-service",
            "--all-targets",
        ]),
        (true, "testkit") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-testkit",
            "--all-targets",
        ]),
        (true, "screens") => Some(vec!["npm", "--prefix", "app", "test", "-w", "screens"]),
        (true, "shell") => Some(vec![
            "cargo",
            "test",
            "-p",
            "thread-flow-shell",
            "--all-targets",
        ]),
        _ => None,
    }
}

/// Reads the arguments, prints the plan when `--plan` is given, and runs the
/// commands otherwise.
fn go(args: &[String], testing: bool) -> Result<(), Failed> {
    let mut plan = false;
    let mut want: Vec<&str> = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--plan" => plan = true,
            other => {
                let known = PARTS.contains(&other);
                if !known {
                    return Err(Failed::new(
                        format!(
                            "xtask: no part named '{other}'; the parts are: {}",
                            PARTS.join(" ")
                        ),
                        2,
                    ));
                }
                want.push(other);
            }
        }
    }
    if want.is_empty() {
        want.extend(PARTS);
    }
    let verb = if testing { "test" } else { "build" };
    for part in PARTS {
        if !want.contains(&part) {
            continue;
        }
        println!("== {verb} {part}");
        match command(testing, part) {
            Some(words) => {
                if plan {
                    println!("   {}", words.join(" "));
                } else {
                    run::run(&words)?;
                }
            }
            None => println!("   no tests of its own here"),
        }
    }
    println!("== done");
    Ok(())
}
