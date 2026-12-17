// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A text shown as it reads on Unix (`thread_flow_testkit::shown`), so one
//! baseline holds on every system. Each text is made as this system makes
//! it, with `Path::join` and this system's ending of a program's file; what
//! is shown is the same on every system.

use std::env::consts::EXE_SUFFIX;
use std::path::{Path, PathBuf};

use rstest::rstest;
use thread_flow_testkit::shown::as_on_unix;

/// A place a test's run is given, as this system writes one.
fn repo() -> PathBuf {
    std::env::temp_dir().join("a-repo")
}

/// `rest` under [`repo`], joined as this system joins a path.
fn under(rest: &[&str]) -> String {
    rest.iter()
        .fold(repo(), |path, part| path.join(part))
        .display()
        .to_string()
}

/// `text` shown with [`repo`] as `<repo>`, the home `/home/p` as itself,
/// and the program `hub` named without its ending.
fn shown(text: &str) -> String {
    as_on_unix(
        text,
        &[(&repo(), "<repo>"), (Path::new("/home/p"), "/home/p")],
        &["hub"],
    )
}

#[rstest]
#[case::a_place_is_its_word(repo().display().to_string(), "<repo>")]
#[case::a_path_under_a_place_has_slashes(under(&["target", "debug"]), "<repo>/target/debug")]
#[case::a_program_has_no_ending(
    under(&["target", format!("hub{EXE_SUFFIX}").as_str()]),
    "<repo>/target/hub"
)]
#[case::a_place_in_a_line(
    format!("run {} --port 1", under(&["a b"])),
    "run <repo>/a b --port 1"
)]
#[case::a_place_escaped_as_debug_escapes_it(
    format!("{:?}", under(&["x", "y"])),
    "\"<repo>/x/y\""
)]
#[case::a_home_given_with_slashes_and_joined_by_the_system(
    PathBuf::from("/home/p").join("data").join("dumps").display().to_string(),
    "/home/p/data/dumps"
)]
#[case::a_path_that_starts_at_no_place_is_left_as_it_is("/d/one --data /d/two".to_owned(), "/d/one --data /d/two")]
#[case::a_line_ends_a_path(format!("{}\n/x", under(&["a"])), "<repo>/a\n/x")]
fn a_text_is_shown_as_it_reads_on_unix(#[case] text: String, #[case] expected: &str) {
    assert_eq!(shown(&text), expected);
}

/// A place in Windows' long form, as the standard library's real place of
/// a folder gives it there, is the place too.
#[test]
fn a_place_in_the_long_form_is_its_word() {
    let long = format!(r"\\?\{}", repo().display().to_string().replace('/', "\\"));

    assert_eq!(shown(&format!("at {long}")), "at <repo>");
}
