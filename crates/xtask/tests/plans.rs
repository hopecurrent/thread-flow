// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Baselines of what the tooling would run: each command line's `--plan`,
//! and its usage when it is refused, with the repo's root, the home
//! folder, and `stol`'s pin named by words. A change in what a command runs is a diff a person
//! reviews (`cargo insta review`).

use std::path::Path;
use std::process::Command;

/// The command lines whose plans are kept.
const LINES: [&[&str]; 20] = [
    &["build", "--plan"],
    &["build", "--plan", "shell"],
    &["test", "--plan"],
    &["live", "--plan"],
    &[
        "live",
        "--plan",
        "--name",
        "demo",
        "--port",
        "1430",
        "--model",
        "a/b",
        "--network",
    ],
    &["live", "--plan", "--", "--character", "wren"],
    &["live", "--plan", "--port", "1420"],
    &["app", "--plan"],
    &[
        "app",
        "--plan",
        "--name",
        "proto",
        "--dump",
        "--network",
        "--log",
        "verbose",
    ],
    &["app", "--plan", "--port", "1430"],
    &[
        "keep-dump",
        "--plan",
        "--name",
        "proto",
        "59",
        "raw-markdown",
    ],
    &["keep-dump", "--plan", "59"],
    &["migrate", "--plan"],
    &["migrate", "--plan", "--data", "/d/one", "--data", "/d/two"],
    &["stol", "--plan"],
    &["stol", "--plan", "--name", "demo"],
    &["stol", "--plan", "--data", "/d/one"],
    &["stol", "main"],
    &["setup", "fly"],
    &["fly"],
];

#[test]
fn each_plan_reads_as_kept() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the repo's root")
        .display()
        .to_string();
    // What `stol.pin` holds, named by words: a moved pin changes no plan,
    // and the plan reads the same on every platform `stol` is fetched for.
    let mut pinned = include_str!("../../../stol.pin")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let pin = pinned.next().expect("the tag's line");
    let assets: Vec<(&str, &str)> = pinned
        .map(|line| line.split_once("  ").expect("a checksum and a name"))
        .collect();
    let mut said = String::new();
    for line in LINES {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(line)
            .env("HOME", "/home/p")
            .output()
            .expect("the binary runs");
        let mut text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .replace(&root, "<repo>");
        for (sum, asset) in &assets {
            text = text.replace(sum, "<sha256>").replace(asset, "<asset>");
        }
        let text = text.replace(pin, "<pin>");
        said.push_str(&format!(
            "$ cargo xtask {}\n{}[exit {}]\n\n",
            line.join(" "),
            text,
            output.status.code().unwrap_or(-1)
        ));
    }
    insta::assert_snapshot!("plans", said);
}
