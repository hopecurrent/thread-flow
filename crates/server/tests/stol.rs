// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The pin `stol` is built from, and where its binary is kept
//! (`crates/server/src/stol.rs`): `WEAVE-pin`, `specs/11-weaves.md`. No test
//! here reaches the network or builds `stol`.

use rstest::rstest;
use std::fs;
use std::path::{Path, PathBuf};
use thread_flow_server::stol::{Built, NotAPin, Pin, binary, built, built_at};

/// A full commit id.
const FULL: &str = "0123456789abcdef0123456789abcdef01234567";

/// A fresh, empty folder for `test`, outside the tree.
fn folder(test: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("server-stol-{test}-{}", std::process::id()));
    // A folder left from an earlier run goes first; none is no failure.
    drop(fs::remove_dir_all(&folder));
    fs::create_dir_all(&folder).expect("the folder");
    folder
}

/// `WEAVE-pin`: a full commit id is the pin, among comments and blank lines.
#[rstest]
#[case::alone(FULL)]
#[case::with_a_newline("0123456789abcdef0123456789abcdef01234567\n")]
#[case::after_comments("# why\n\n# more\n0123456789abcdef0123456789abcdef01234567\n")]
#[case::with_spaces_around("  0123456789abcdef0123456789abcdef01234567  \r\n")]
fn a_full_commit_id_is_read_as_the_pin(#[case] written: &str) {
    assert_eq!(
        Pin::read(written).map(|pin| pin.id().to_owned()),
        Ok(FULL.to_owned())
    );
}

/// `WEAVE-pin`: a branch name, a tag, or a short id is refused.
#[rstest]
#[case::a_branch("main")]
#[case::a_branch_with_a_slash("feat/stol-at-a-pin")]
#[case::a_ref("refs/heads/main")]
#[case::a_tag("v0.1.0")]
#[case::a_short_id("0123456")]
#[case::one_short("0123456789abcdef0123456789abcdef0123456")]
#[case::one_long("0123456789abcdef0123456789abcdef012345678")]
#[case::uppercase("0123456789ABCDEF0123456789ABCDEF01234567")]
#[case::not_hex("0123456789abcdef0123456789abcdef0123456g")]
#[case::a_sha_256("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")]
#[case::forty_letters_of_a_branch("the-branch-whose-name-is-forty-chars-long")]
#[case::not_ascii("0123456789abcdef0123456789abcdef012345\u{e9}")]
#[case::head("HEAD")]
fn what_is_not_a_full_commit_id_is_refused(#[case] written: &str) {
    assert_eq!(
        Pin::read(written),
        Err(NotAPin::NotFull(written.to_owned()))
    );
}

/// `WEAVE-pin`: the pin is one commit, so none and two are refused.
#[rstest]
#[case::empty("", NotAPin::Nothing)]
#[case::only_comments("# no commit here\n\n", NotAPin::Nothing)]
#[case::two_ids(
    "0123456789abcdef0123456789abcdef01234567\n0123456789abcdef0123456789abcdef01234567\n",
    NotAPin::Several
)]
#[case::an_id_and_a_branch("0123456789abcdef0123456789abcdef01234567\nmain\n", NotAPin::Several)]
fn no_commit_and_more_than_one_are_refused(#[case] written: &str, #[case] why: NotAPin) {
    assert_eq!(Pin::read(written), Err(why));
}

/// `WEAVE-pin`: each refusal is said in words.
#[rstest]
#[case(NotAPin::Nothing, "stol.pin names no commit")]
#[case(NotAPin::Several, "stol.pin names more than one commit")]
#[case(
    NotAPin::NotFull(String::from("main")),
    "stol.pin: 'main' is not a full commit id: the pin is 40 characters of 0-9 and a-f, never a branch, a tag, or a short id"
)]
fn a_refusal_says_why_in_words(#[case] why: NotAPin, #[case] words: &str) {
    assert_eq!(why.to_string(), words);
}

/// `WEAVE-pin`: the tree's one pin is a full commit id.
#[test]
fn the_pin_written_in_the_tree_is_a_full_commit_id() {
    assert_eq!(Pin::of_the_tree().map(|pin| pin.id().len()), Ok(40));
}

/// `WEAVE-pin`: the binary's path holds the commit, so a new pin is a new path.
#[test]
fn the_binary_is_kept_under_the_data_folder_at_a_path_that_holds_the_commit() {
    let pin = Pin::read(FULL).expect("a full commit id");
    assert_eq!(
        binary(Path::new("/d"), &pin),
        Path::new("/d/stol/0123456789abcdef0123456789abcdef01234567/stol")
    );
}

/// `WEAVE-pin`: a data folder with no binary for the pin says it is not there.
#[test]
fn a_data_folder_without_the_binary_says_it_is_not_here() {
    let data = folder("absent");
    let pin = Pin::read(FULL).expect("a full commit id");
    let found = built_at(&data, pin.clone());
    fs::remove_dir_all(&data).expect("the folder goes");
    assert_eq!(
        found,
        Built {
            path: binary(&data, &pin),
            pin,
            here: false
        }
    );
}

/// `WEAVE-pin`: a binary built for another pin is not this pin's.
#[test]
fn a_binary_built_at_another_pin_is_not_here_for_this_one() {
    let data = folder("another");
    let other = Pin::read(&"f".repeat(40)).expect("a full commit id");
    fs::create_dir_all(data.join("stol").join(other.id())).expect("its folder");
    fs::write(binary(&data, &other), b"").expect("the other binary");
    let found = built_at(&data, Pin::read(FULL).expect("a full commit id"));
    fs::remove_dir_all(&data).expect("the folder goes");
    assert!(!found.here);
}

/// `WEAVE-pin`: the server finds the binary built for the tree's pin.
#[test]
fn the_binary_for_the_trees_pin_is_here_once_it_is_kept() {
    let data = folder("here");
    let pin = Pin::of_the_tree().expect("the tree's pin");
    fs::create_dir_all(data.join("stol").join(pin.id())).expect("its folder");
    fs::write(binary(&data, &pin), b"").expect("the binary");
    let found = built(&data);
    fs::remove_dir_all(&data).expect("the folder goes");
    assert_eq!(
        found,
        Ok(Built {
            path: binary(&data, &pin),
            pin,
            here: true
        })
    );
}

/// `WEAVE-pin`: a folder where the binary should be is not the binary.
#[test]
fn a_folder_at_the_binarys_path_is_not_the_binary() {
    let data = folder("folder");
    let pin = Pin::read(FULL).expect("a full commit id");
    fs::create_dir_all(binary(&data, &pin)).expect("a folder at its path");
    let found = built_at(&data, pin);
    fs::remove_dir_all(&data).expect("the folder goes");
    assert!(!found.here);
}
