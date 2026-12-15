// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
#![cfg(unix)]
//! The file `env` in the data folder (`PROG-env-file`), each in a folder of the
//! test's own. Every value is made up.

mod common;

use common::{Scratch, env_file};
use rstest::rstest;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use thread_flow_server::args::Options;
use thread_flow_server::env_file::EnvFile;
use thread_flow_server::log::FileSlot;
use thread_flow_server::run;

/// What `name` is with a file of `text` before an environment that holds
/// `from the process` under every name.
fn found(text: &str, name: &str) -> Option<String> {
    let scratch = Scratch::new("env-file");
    env_file(scratch.path(), text);
    let file = EnvFile::read(scratch.path()).expect("the file reads");
    file.before(Arc::new(|_| Some(String::from("from the process"))))(name)
}

/// Why a file of `text` is refused, with its place taken out.
fn refused(text: &str) -> String {
    let scratch = Scratch::new("env-file-refused");
    let file = env_file(scratch.path(), text);
    EnvFile::read(scratch.path())
        .err()
        .expect("the file is refused")
        .replace(&file.display().to_string(), "FILE")
}

#[rstest]
#[case::a_name_in_the_file_wins("A_KEY=made-up\n", "made-up")]
#[case::space_around_the_name_and_the_value("  A_KEY = made-up  \n", "made-up")]
#[case::a_value_keeps_its_own_signs("A_KEY=a=b#c \"d\"\n", "a=b#c \"d\"")]
#[case::comments_and_empty_lines("# A_KEY=old\n\n  # more\nA_KEY=made-up", "made-up")]
#[case::an_empty_value_wins_too("A_KEY=\n", "")]
#[case::a_name_not_in_the_file("OTHER=made-up\n", "from the process")]
fn prog_env_file_the_file_stands_before_the_process(#[case] text: &str, #[case] expected: &str) {
    assert_eq!(found(text, "A_KEY").as_deref(), Some(expected));
}

#[test]
fn prog_env_file_with_no_file_the_process_is_all_there_is() {
    let scratch = Scratch::new("env-file-none");
    let file = EnvFile::read(scratch.path()).expect("no file is no fault");
    assert!(file.names().is_empty());
    assert_eq!(file.path(), scratch.join("env"));
}

/// A line that is not `NAME=value` may hold a key, so it is told by its
/// number and never shown.
#[rstest]
#[case::no_sign("made-up-value\n", 1)]
#[case::a_shell_word("# a note\nexport A_KEY=made-up-value\n", 2)]
#[case::no_name("=made-up-value\n", 1)]
#[case::a_digit_first("1KEY=made-up-value\n", 1)]
fn prog_env_file_a_line_that_is_not_one_is_named_by_its_number(
    #[case] text: &str,
    #[case] line: usize,
) {
    assert_eq!(
        refused(text),
        format!("line {line} of FILE is not NAME=value")
    );
}

#[rstest]
#[case::the_group_reads(0o640)]
#[case::everybody_reads(0o644)]
#[case::the_group_writes(0o620)]
fn prog_env_file_a_file_others_can_open_stops_the_start_and_says_what_to_run(#[case] mode: u32) {
    let scratch = Scratch::new("env-file-open");
    let mut options = Options::with_defaults(scratch.path().to_path_buf());
    options.folder = Some(scratch.join("work"));
    let file = env_file(scratch.path(), "A_KEY=made-up-value\n");
    fs::set_permissions(&file, fs::Permissions::from_mode(mode)).expect("its mode");
    let place = fs::canonicalize(&file)
        .expect("its place")
        .display()
        .to_string();

    let why = run::open(&options, &FileSlot::default()).err();

    assert_eq!(
        why,
        Some(format!(
            "other accounts on this device can open {place}, which may hold a key. \
             Run: chmod 600 '{place}'"
        ))
    );
}
