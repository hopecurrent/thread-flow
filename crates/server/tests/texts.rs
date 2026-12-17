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
use thread_flow_testkit::shown::as_on_unix;

/// The command lines, each with the variables set.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    args: Vec<String>,
    #[serde(default)]
    env: std::collections::BTreeMap<String, String>,
}

/// The variables every line reads besides its own: each system's own home
/// variable names a folder, so the default data folder is there on every
/// system, and is shown by one word.
const HOMES: &[(&str, &str)] = &[("HOME", "/home/p"), ("APPDATA", "/home/p/AppData/Roaming")];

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

/// One baseline on every system: the folder this system keeps apps' data
/// in is shown as `<app data>`, and the text as it reads on Unix
/// (`thread_flow_testkit::shown::as_on_unix`).
#[test]
fn each_command_line_reads_as_kept() {
    let lines: Vec<Line> =
        serde_json::from_str(include_str!("texts/command-lines.json")).expect("the lines read");
    let homes = |name: &str| {
        HOMES
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    };
    let app_data = thread_flow_system::app_data_folder(&|name| homes(name).map(Into::into))
        .expect("every system's home is set");
    let mut said = String::new();
    for line in &lines {
        let env = |name: &str| line.env.get(name).cloned().or_else(|| homes(name));
        let read = match args::read(&line.args, &env) {
            Ok(Asked::Run(options)) => format!("{options:#?}"),
            Ok(other) => format!("{other:?}"),
            Err(why) => format!("error: {why}"),
        };
        said.push_str(&format!(
            "$ thread-flow-hub {} (with {:?})\n{read}\n\n",
            line.args.join(" "),
            line.env
        ));
    }
    insta::assert_snapshot!(
        "hub-command-lines",
        as_on_unix(&said, &[(&app_data, "<app data>")], &[])
    );
}
