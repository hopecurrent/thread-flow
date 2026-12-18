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
//!
//! One baseline holds on every system: each text is shown as it reads on
//! Unix (`thread_flow_testkit::shown::as_on_unix`), with `/` between a
//! path's parts and a program's name without the ending of its file. What
//! a plan holds that depends on the desk or the platform is kept apart: the
//! live plans name the sandbox runtime when the desk has it installed, and
//! the plans of `stol` need `stol.pin` to hold the asset of the platform at
//! hand.

use std::path::Path;
use std::process::Command;

use thread_flow_testkit::shown::as_on_unix;

/// The command lines whose plans are kept, but those of `live` and of a
/// fetch of `stol`.
const LINES: [&[&str]; 13] = [
    &["build", "--plan"],
    &["build", "--plan", "shell"],
    &["test", "--plan"],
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
    &["stol", "main"],
    &["setup", "fly"],
    &["fly"],
];

/// The command lines of `live`, whose plans name the sandbox runtime.
const LIVE_LINES: [&[&str]; 4] = [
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
];

/// The command lines that plan a fetch of `stol`.
const STOL_LINES: [&[&str]; 3] = [
    &["stol", "--plan"],
    &["stol", "--plan", "--name", "demo"],
    &["stol", "--plan", "--data", DATA],
];

/// The sandbox runtime's entry file under the repo's root, which the live
/// plans name when it is there.
const SANDBOX: &str = "app/node_modules/@anthropic-ai/sandbox-runtime/dist/cli.js";

/// The home the tooling is run with.
const HOME: &str = "/home/p";

/// The data folder a plan of `stol` is given, shown as given on every system.
const DATA: &str = "/d/one";

/// The programs a plan runs, named without their files' ending.
const PROGRAMS: &[&str] = &["thread-flow-hub", "thread-flow-shell", "stol"];

/// The repo's root.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the repo's root")
}

/// What each of `lines` says, run by the tooling, shown as on Unix, with
/// what `stol.pin` holds named by words: a moved pin changes no plan.
fn said_by(lines: &[&[&str]]) -> String {
    let mut pinned = include_str!("../../../stol.pin")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let pin = pinned.next().expect("the tag's line");
    let assets: Vec<(&str, &str)> = pinned
        .map(|line| line.split_once("  ").expect("a checksum and a name"))
        .collect();
    let mut said = String::new();
    for line in lines {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(*line)
            .env("HOME", HOME)
            .output()
            .expect("the binary runs");
        let mut text = as_on_unix(
            &format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
            &[
                (root(), "<repo>"),
                (Path::new(HOME), HOME),
                (Path::new(DATA), DATA),
            ],
            PROGRAMS,
        );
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
    said
}

#[test]
fn each_plan_reads_as_kept() {
    insta::assert_snapshot!("plans", said_by(&LINES));
}

/// The live plans name the sandbox runtime the desk has installed
/// (`npm ci` in `app`); on a desk without it they cannot read as kept, and
/// this says so before it compares.
#[test]
fn each_live_plan_reads_as_kept() {
    let sandbox = root().join(SANDBOX);
    assert!(
        sandbox.is_file(),
        "the live plans are kept with the sandbox runtime installed, and this desk has none at {}",
        sandbox.display()
    );

    insta::assert_snapshot!("live-plans", said_by(&LIVE_LINES));
}

/// The plans of a fetch of `stol` need `stol.pin` to hold the checksum of
/// the platform at hand's asset; where it holds none, the tooling says so
/// and the plans cannot read as kept.
#[test]
fn each_stol_plan_reads_as_kept() {
    insta::assert_snapshot!("stol-plans", said_by(&STOL_LINES));
}
