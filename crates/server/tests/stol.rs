// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The release `stol` comes from, and where its binary is kept
//! (`crates/server/src/stol.rs`): `WEAVE-pin`, `specs/11-weaves.md`. No test
//! here reaches the network or fetches `stol`.

use rstest::rstest;
use std::fs;
use std::path::{Path, PathBuf};
use thread_flow_server::stol::{Built, NotAPin, Pin, binary, built, built_at};

/// A release's tag.
const TAG: &str = "v0.1.0-rc.2";

/// A SHA-256, and another.
const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// The pin of [`TAG`] with no asset.
fn pin() -> Pin {
    Pin::read(TAG).expect("a tag")
}

/// A fresh, empty folder for `test`, outside the tree.
fn folder(test: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("server-stol-{test}-{}", std::process::id()));
    // A folder left from an earlier run goes first; none is no failure.
    drop(fs::remove_dir_all(&folder));
    fs::create_dir_all(&folder).expect("the folder");
    folder
}

/// `WEAVE-pin`: a release's tag is the pin, among comments and blank lines.
#[rstest]
#[case::alone("v0.1.0-rc.2")]
#[case::with_a_newline("v0.1.0-rc.2\n")]
#[case::after_comments("# why\n\n# more\nv0.1.0-rc.2\n")]
#[case::with_spaces_around("  v0.1.0-rc.2  \r\n")]
#[case::with_an_asset(
    "v0.1.0-rc.2\n0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  a.tar.gz\n"
)]
fn a_releases_tag_is_read_as_the_pin(#[case] written: &str) {
    assert_eq!(
        Pin::read(written).map(|pin| pin.id().to_owned()),
        Ok(TAG.to_owned())
    );
}

/// `WEAVE-pin`: a tag is a `v` and then a number, whatever follows it.
#[rstest]
#[case("v1")]
#[case("v0.1.0")]
#[case("v10.20.30-rc.1+build.5")]
fn a_v_and_then_a_number_is_a_tag(#[case] written: &str) {
    assert_eq!(
        Pin::read(written).map(|pin| pin.id().to_owned()),
        Ok(written.to_owned())
    );
}

/// `WEAVE-pin`: a branch name, a bare commit, or a short id is refused.
#[rstest]
#[case::a_branch("main")]
#[case::a_branch_with_a_slash("feat/stol-at-a-pin")]
#[case::a_ref("refs/heads/main")]
#[case::a_ref_to_a_tag("refs/tags/v0.1.0")]
#[case::a_tag_without_v("0.1.0")]
#[case::a_bare_commit("0123456789abcdef0123456789abcdef01234567")]
#[case::a_short_id("0123456")]
#[case::a_bare_sha_256("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")]
#[case::a_v_alone("v")]
#[case::a_v_and_a_word("version")]
#[case::an_uppercase_v("V0.1.0")]
#[case::a_tag_with_a_slash("v0.1.0/x")]
#[case::a_tag_that_climbs("v0/../..")]
#[case::not_ascii("v0.1.\u{e9}")]
#[case::head("HEAD")]
fn what_is_not_a_releases_tag_is_refused(#[case] written: &str) {
    assert_eq!(
        Pin::read(written),
        Err(NotAPin::NotATag(written.to_owned()))
    );
}

/// `WEAVE-pin`: a tag with a word after it is not a tag.
#[test]
fn a_tag_with_a_word_after_it_is_refused() {
    assert_eq!(
        Pin::read("v0.1.0 main"),
        Err(NotAPin::NotATag(String::from("v0.1.0 main")))
    );
}

/// `WEAVE-pin`: the pin is one release, so no line at all is refused.
#[rstest]
#[case::empty("")]
#[case::only_comments("# no release here\n\n")]
fn no_release_is_refused(#[case] written: &str) {
    assert_eq!(Pin::read(written), Err(NotAPin::Nothing));
}

/// `WEAVE-pin`: the pin holds each asset's SHA-256 beside its name.
#[test]
fn the_pin_holds_each_assets_checksum_by_its_name() {
    let pin = Pin::read(&format!(
        "# the release\n{TAG}\n# its assets\n{SUM}  one.tar.gz\n\n{OTHER} two.tar.gz\n"
    ))
    .expect("a pin");
    assert_eq!(
        (pin.sum("one.tar.gz"), pin.sum("two.tar.gz")),
        (Ok(SUM), Ok(OTHER))
    );
}

/// `WEAVE-pin`: an asset the pin holds no checksum for is refused.
#[rstest]
#[case::no_asset_at_all("v0.1.0-rc.2\n")]
#[case::another_asset(
    "v0.1.0-rc.2\n0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  two.tar.gz\n"
)]
fn an_asset_with_no_checksum_in_the_pin_is_refused(#[case] written: &str) {
    assert_eq!(
        Pin::read(written).expect("a pin").sum("one.tar.gz"),
        Err(NotAPin::NoSum(String::from("one.tar.gz")))
    );
}

/// `WEAVE-pin`: a line after the tag that is not a 64-hex SHA-256 and one
/// name is refused.
#[rstest]
#[case::a_second_tag("v0.2.0")]
#[case::a_name_alone("one.tar.gz")]
#[case::a_checksum_alone("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")]
#[case::the_name_first(
    "one.tar.gz 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
)]
#[case::one_short("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde one.tar.gz")]
#[case::one_long("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0 one.tar.gz")]
#[case::uppercase("0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF one.tar.gz")]
#[case::not_hex("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdeg one.tar.gz")]
#[case::a_commit_id("0123456789abcdef0123456789abcdef01234567 one.tar.gz")]
#[case::three_words(
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef one.tar.gz more"
)]
fn a_line_that_is_not_a_checksum_and_a_name_is_refused(#[case] line: &str) {
    assert_eq!(
        Pin::read(&format!("{TAG}\n{line}\n")),
        Err(NotAPin::NotASum(line.to_owned()))
    );
}

/// `WEAVE-pin`: an asset has one checksum, so naming it twice is refused.
#[test]
fn an_asset_named_twice_is_refused() {
    assert_eq!(
        Pin::read(&format!("{TAG}\n{SUM} one.tar.gz\n{OTHER} one.tar.gz\n")),
        Err(NotAPin::Twice(String::from("one.tar.gz")))
    );
}

/// `WEAVE-pin`: each refusal is said in words.
#[rstest]
#[case(NotAPin::Nothing, "stol.pin names no release")]
#[case(
    NotAPin::NotATag(String::from("main")),
    "stol.pin: 'main' is not a release's tag: the pin is a tag such as v0.1.0, a v and then a number, never a branch or a bare commit"
)]
#[case(
    NotAPin::NotASum(String::from("abc one.tar.gz")),
    "stol.pin: 'abc one.tar.gz' is not an asset's checksum: a line after the tag is a SHA-256, 64 characters of 0-9 and a-f, and then the asset's name"
)]
#[case(
    NotAPin::Twice(String::from("one.tar.gz")),
    "stol.pin names the asset one.tar.gz twice"
)]
#[case(
    NotAPin::NoSum(String::from("one.tar.gz")),
    "stol.pin holds no checksum for the asset one.tar.gz"
)]
fn a_refusal_says_why_in_words(#[case] why: NotAPin, #[case] words: &str) {
    assert_eq!(why.to_string(), words);
}

/// `WEAVE-pin`: the tree's one pin is a release's tag, with a checksum for
/// the asset of each platform `stol` is fetched for.
#[rstest]
#[case("aarch64-apple-darwin", "tar.gz")]
#[case("x86_64-unknown-linux-musl", "tar.gz")]
#[case("aarch64-unknown-linux-musl", "tar.gz")]
#[case("x86_64-pc-windows-msvc", "zip")]
fn the_pin_written_in_the_tree_holds_a_checksum_for_each_platform(
    #[case] platform: &str,
    #[case] packed: &str,
) {
    let pin = Pin::of_the_tree().expect("the tree's pin");
    let asset = format!("stol-{}-{platform}.{packed}", pin.id());
    assert_eq!(pin.sum(&asset).map(str::len), Ok(64));
}

/// `WEAVE-pin`: the binary's path holds the tag, so a new pin is a new path;
/// the binary's file is named as this system names a program's file.
#[test]
fn the_binary_is_kept_under_the_data_folder_at_a_path_that_holds_the_tag() {
    assert_eq!(
        binary(Path::new("/d"), &pin()),
        Path::new("/d")
            .join("stol")
            .join("v0.1.0-rc.2")
            .join(thread_flow_system::program_file_name("stol"))
    );
}

/// `WEAVE-pin`: a data folder with no binary for the pin says it is not there.
#[test]
fn a_data_folder_without_the_binary_says_it_is_not_here() {
    let data = folder("absent");
    let found = built_at(&data, pin());
    fs::remove_dir_all(&data).expect("the folder goes");
    assert_eq!(
        found,
        Built {
            path: binary(&data, &pin()),
            pin: pin(),
            here: false
        }
    );
}

/// `WEAVE-pin`: a binary kept for another pin is not this pin's.
#[test]
fn a_binary_kept_for_another_pin_is_not_here_for_this_one() {
    let data = folder("another");
    let other = Pin::read("v9.9.9").expect("a tag");
    fs::create_dir_all(data.join("stol").join(other.id())).expect("its folder");
    fs::write(binary(&data, &other), b"").expect("the other binary");
    let found = built_at(&data, pin());
    fs::remove_dir_all(&data).expect("the folder goes");
    assert!(!found.here);
}

/// `WEAVE-pin`: the server finds the binary kept for the tree's pin.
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
    fs::create_dir_all(binary(&data, &pin())).expect("a folder at its path");
    let found = built_at(&data, pin());
    fs::remove_dir_all(&data).expect("the folder goes");
    assert!(!found.here);
}
