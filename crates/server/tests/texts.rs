// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Baselines of the hub's words: its help, its version, and what each
//! command line in `tests/texts/command-lines.json` reads as, the options
//! with every default filled in, or the error. A change in what the hub
//! says, or in a default, is a diff a person reviews (`cargo insta review`).

use serde::Deserialize;
use thread_flow_server::args::{self, Asked, HELP, VERSION};

/// The command lines, each with the system it reads on and the variables set.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    args: Vec<String>,
    #[serde(default = "macos")]
    os: String,
    #[serde(default)]
    env: std::collections::BTreeMap<String, String>,
}

fn macos() -> String {
    String::from("macos")
}

#[test]
fn the_help_reads_as_kept() {
    insta::assert_snapshot!("hub-help", HELP);
}

#[test]
fn the_version_reads_as_kept() {
    insta::assert_snapshot!(
        "hub-version",
        VERSION.replace(env!("CARGO_PKG_VERSION"), "<version>")
    );
}

#[test]
fn each_command_line_reads_as_kept() {
    let lines: Vec<Line> =
        serde_json::from_str(include_str!("texts/command-lines.json")).expect("the lines read");
    let mut said = String::new();
    for line in &lines {
        let env = |name: &str| {
            line.env
                .get(name)
                .cloned()
                .or_else(|| (name == "HOME").then(|| String::from("/home/p")))
        };
        let read = match args::read(&line.args, &line.os, &env) {
            Ok(Asked::Run(options)) => format!("{options:#?}"),
            Ok(other) => format!("{other:?}"),
            Err(why) => format!("error: {why}"),
        };
        said.push_str(&format!(
            "$ thread-flow-hub {} (on {}, with {:?})\n{read}\n\n",
            line.args.join(" "),
            line.os,
            line.env
        ));
    }
    insta::assert_snapshot!("hub-command-lines", said);
}
