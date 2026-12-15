// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The folder seam's answers (`specs/06-resources.md`, `FOLD-calls`).

use rstest::rstest;
use std::path::{Path, PathBuf};
use thread_flow_ports::folder::{Committed, Head, Location, Merge, OutsideKind, Place, place_name};

fn text(words: &str) -> String {
    words.to_owned()
}

#[test]
fn a_local_location_answers_its_path_and_comparisons() {
    let path = PathBuf::from("/tmp/thread-flow");
    let location = Location::local(&path);
    assert_eq!(location.path(), Some(path.as_path()));
    assert!(location.is_local());
    assert_eq!(location, path);
    assert_eq!(location, path.as_path());
    assert_eq!(location, "/tmp/thread-flow");
    assert_ne!(location, PathBuf::from("/tmp/other"));
    assert!(<Location as PartialEq<Path>>::eq(
        &location,
        Path::new("/tmp/thread-flow")
    ));
    assert!(!<Location as PartialEq<Path>>::eq(
        &location,
        Path::new("/tmp/other")
    ));
    assert_ne!(location, Path::new("/tmp/other"));
    assert_ne!(location, "/tmp/other");
    assert_eq!(location.as_path(), path.as_path());
    assert_eq!(Path::new(&location), path.as_path());
}

#[test]
fn a_remote_location_has_no_local_path() {
    let location = Location::remote("cloud://places");
    assert_eq!(location.path(), None);
    assert_eq!(location.as_path(), Path::new(""));
    assert!(!location.is_local());
    assert_eq!(location.to_string(), "cloud://places");
}

#[test]
fn a_local_location_reads_and_writes_as_its_path() {
    let location = serde_json::from_str::<Location>("\"/tmp/thread-flow\"").expect("a path");
    assert_eq!(location, PathBuf::from("/tmp/thread-flow"));
    assert_eq!(
        serde_json::to_string(&location).expect("json"),
        "\"/tmp/thread-flow\""
    );
    let named: Location = serde_json::from_str(r#"{"local":"/tmp/thread-flow"}"#).expect("local");
    assert_eq!(named, PathBuf::from("/tmp/thread-flow"));
    let remote: Location = serde_json::from_str(r#"{"remote":"cloud://places"}"#).expect("remote");
    assert_eq!(format!("{remote}"), "cloud://places");
    assert!(serde_json::from_str::<Location>("3").is_err());
}

#[test]
fn a_committed_answers_its_sha_or_nothing() {
    let nothing = Committed::Nothing;
    let made = Committed::Sha(String::from("abc"));
    assert!(nothing.is_nothing());
    assert_eq!(nothing.sha(), None);
    assert!(!made.is_nothing());
    assert_eq!(made.sha(), Some("abc"));
}

#[test]
fn a_place_answers_its_head_and_a_card_names_its_place() {
    let place = Place {
        root: Location::local("/tmp/place"),
        head: String::from("abc"),
        branch: String::from("main"),
    };
    assert_eq!(
        place.head(),
        Head {
            sha: String::from("abc"),
            branch: String::from("main"),
        }
    );
    assert_eq!(place_name(7), "7");
}

#[test]
fn the_folder_answers_have_their_public_shapes() {
    let conflict = Merge::Conflict(vec![Path::new("a.txt").to_path_buf()]);
    assert_eq!(conflict, Merge::Conflict(vec![PathBuf::from("a.txt")]));
}

/// `OUT-card`: a kind names the branch it is about, or only a sha.
#[rstest]
#[case::pushed(OutsideKind::Pushed { branch: text("card-7"), sha: text("abc") }, Some("card-7"), "abc")]
#[case::passed(OutsideKind::GatePassed { sha: text("abc"), entry: text("ok") }, None, "abc")]
#[case::failed(OutsideKind::GateFailed { sha: text("abc"), log_tail: text("no") }, None, "abc")]
#[case::asked(OutsideKind::ReviewAsked { branch: text("card-7"), who: text("ann") }, Some("card-7"), "")]
#[case::approved(OutsideKind::ReviewApproved { who: text("ann"), sha: text("abc") }, None, "abc")]
#[case::merged(OutsideKind::Merged { branch: text("card-7"), sha: text("abc") }, Some("card-7"), "abc")]
#[case::closed(OutsideKind::Closed { branch: text("card-7"), why: text("old") }, Some("card-7"), "")]
fn out_event_a_kind_names_its_branch_or_its_sha(
    #[case] kind: OutsideKind,
    #[case] branch: Option<&str>,
    #[case] sha: &str,
) {
    assert_eq!((kind.branch(), kind.sha()), (branch, sha));
}
