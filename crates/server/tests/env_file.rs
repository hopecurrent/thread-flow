// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The file `env` in the data folder (`PROG-env-file`), each in a folder of the
//! test's own. Every value is made up.

mod common;

use common::{Scratch, env_file};
use rstest::rstest;
use std::fs;
use std::sync::Arc;
use thread_flow_server::args::Options;
use thread_flow_server::env_file::EnvFile;
use thread_flow_server::log::FileSlot;
use thread_flow_server::run;
use thread_flow_system::{NotPrivate, is_private};
use thread_flow_testkit::place::let_others_read;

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

/// A file others may read, by an entry given to it on Windows or by its
/// mode on Unix, stops the start (`PROG-env-file`), on every system: the
/// words are why, that the file may hold a key, and the line the system
/// part gives to run. That line on each system is the part's, and its tests
/// say it (`crates/system/tests/windows.rs`, `unix.rs`).
#[test]
fn prog_env_file_a_file_others_can_open_stops_the_start_and_says_what_to_run() {
    let scratch = Scratch::new("env-file-open");
    let mut options = Options::with_defaults(scratch.path().to_path_buf());
    options.folder = Some(scratch.join("work"));
    let file = scratch.join("env");
    fs::write(&file, "A_KEY=made-up-value\n").expect("the file is written as any file is");
    let_others_read(&file);
    let place = fs::canonicalize(&file).expect("its place");
    let not = thread_flow_system::open_private_file(&place).expect_err("others may read it");
    let not = NotPrivate::of(&not).expect("the part says why");

    let why = run::open(&options, &FileSlot::default()).err();

    assert_eq!(
        (is_private(&file).ok(), why),
        (
            Some(false),
            Some(format!(
                "{}. The file may hold a key. Run: {}",
                not.reason(),
                not.fix().expect("a line mends it")
            ))
        )
    );
}
