// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The paths an answer could mean (`WALK-candidates`): what code finds, and
//! each bound it keeps. The home is a scratch folder of the test's own,
//! never the person's.

mod common;

use common::Scratch;
use rstest::rstest;
use thread_flow_walk::find::{Bounds, Found, Places, candidates};
use thread_flow_walk::form::Form;

fn weave() -> Form {
    Form::File {
        suffix: String::from(".stol.json"),
    }
}

/// The kept bounds: three folders deep, twenty candidates, 200 bytes a
/// path, and long enough for a test's few files.
fn bounds() -> Bounds {
    Bounds {
        depth: 3,
        candidates: 20,
        path_bytes: 200,
        millis: 60_000,
    }
}

/// A home with a desktop and documents, and a folder outside it.
fn home() -> Scratch {
    let home = Scratch::new("finding");
    home.file("person/Desktop/tiny.stol.json", "{}");
    home.file("person/Desktop/notes.txt", "");
    home.file("person/Desktop/a/b/deep.stol.json", "{}");
    home.file("person/Desktop/a/b/c/deeper.stol.json", "{}");
    home.file("person/Desktop/.hidden/secret.stol.json", "{}");
    home.file("person/Desktop/.dot.stol.json", "{}");
    home.file("person/Documents/doc.stol.json", "{}");
    home.file("person/elsewhere.stol.json", "{}");
    home.file("work/w.stol.json", "{}");
    home
}

/// The places a search may look: the scratch home, and `folders`.
fn places(home: &Scratch, folders: &[&str]) -> Places {
    Places {
        home: Some(home.root().join("person")),
        folders: folders
            .iter()
            .map(|folder| home.root().join(folder))
            .collect(),
    }
}

/// What was found, with each `HERE` in `paths` the scratch folder.
fn found(home: &Scratch, paths: &[&str], more: bool) -> Found {
    Found {
        paths: paths.iter().map(|path| home.here(path)).collect(),
        more,
    }
}

/// `WALK-candidates`: found, nearest first; three folders deep and no
/// deeper; a hidden folder and a hidden file passed over; other endings
/// left out; and nothing outside the place named.
#[test]
fn walk_candidates_the_files_under_the_place_the_answer_names_are_found_nearest_first() {
    let home = home();
    let got = candidates(
        &weave(),
        "the tiny one on my desktop",
        &places(&home, &[]),
        &bounds(),
    );
    assert_eq!(
        got,
        found(
            &home,
            &[
                "HERE/person/Desktop/tiny.stol.json",
                "HERE/person/Desktop/a/b/deep.stol.json"
            ],
            false
        )
    );
}

#[rstest]
#[case::the_desktop_in_any_case("on my DESKTOP", &["HERE/person/Desktop/tiny.stol.json", "HERE/person/Desktop/a/b/deep.stol.json"])]
#[case::documents("it is in Documents", &["HERE/person/Documents/doc.stol.json"])]
#[case::one_document("a document of mine", &["HERE/person/Documents/doc.stol.json"])]
#[case::downloads_that_are_not_there("in my downloads", &[])]
#[case::no_place_named("the tiny one", &[])]
#[case::two_places("desktop or documents", &["HERE/person/Desktop/tiny.stol.json", "HERE/person/Documents/doc.stol.json", "HERE/person/Desktop/a/b/deep.stol.json"])]
fn walk_candidates_only_the_well_known_places_the_answer_names_are_read(
    #[case] answer: &str,
    #[case] paths: &[&str],
) {
    let home = home();
    let got = candidates(&weave(), answer, &places(&home, &[]), &bounds());
    assert_eq!(got, found(&home, paths, false));
}

#[test]
fn walk_candidates_with_no_home_known_no_well_known_place_is_read() {
    let got = candidates(&weave(), "on my desktop", &Places::default(), &bounds());
    assert_eq!(got, Found::default());
}

#[rstest]
#[case::once(&["work"])]
#[case::named_twice(&["work", "work"])]
#[case::beside_one_that_is_not_there(&["missing", "work"])]
fn walk_candidates_the_folders_thread_flow_was_told_of_are_read_once_each(
    #[case] folders: &[&str],
) {
    let home = home();
    let got = candidates(&weave(), "the w one", &places(&home, folders), &bounds());
    assert_eq!(got, found(&home, &["HERE/work/w.stol.json"], false));
}

#[rstest]
#[case::its_full_path(
    "HERE/person/Desktop/a/b/c/deeper.stol.json",
    "HERE/person/Desktop/a/b/c/deeper.stol.json"
)]
#[case::under_the_home(" ~/Desktop/tiny.stol.json ", "HERE/person/Desktop/tiny.stol.json")]
fn walk_candidates_an_answer_that_is_a_path_of_the_form_is_the_one_candidate(
    #[case] answer: &str,
    #[case] path: &str,
) {
    let home = home();
    let got = candidates(
        &weave(),
        &home.here(answer),
        &places(&home, &["work"]),
        &bounds(),
    );
    assert_eq!(got, found(&home, &[path], false));
}

#[rstest]
#[case::its_full_path("HERE/work")]
#[case::under_the_home("~/../work")]
fn walk_candidates_an_answer_that_is_a_folders_path_is_read_as_a_place(#[case] answer: &str) {
    let home = home();
    let got = candidates(&weave(), &home.here(answer), &places(&home, &[]), &bounds());
    assert_eq!(got.paths.len(), 1, "{got:?}");
    assert!(got.paths[0].ends_with("/work/w.stol.json"), "{got:?}");
}

#[rstest]
#[case::fewer_than_found(1, &["HERE/person/Desktop/tiny.stol.json"], true)]
#[case::as_many_as_found(2, &["HERE/person/Desktop/tiny.stol.json", "HERE/person/Desktop/a/b/deep.stol.json"], false)]
fn walk_candidates_no_more_than_the_cap_are_listed_and_more_is_said(
    #[case] cap: usize,
    #[case] paths: &[&str],
    #[case] more: bool,
) {
    let home = home();
    let got = candidates(
        &weave(),
        "on my desktop",
        &places(&home, &[]),
        &Bounds {
            candidates: cap,
            ..bounds()
        },
    );
    assert_eq!(got, found(&home, paths, more));
}

#[rstest]
#[case::one_folder_deep(1, &["HERE/person/Desktop/tiny.stol.json"])]
#[case::four_folders_deep(4, &["HERE/person/Desktop/tiny.stol.json", "HERE/person/Desktop/a/b/deep.stol.json", "HERE/person/Desktop/a/b/c/deeper.stol.json"])]
fn walk_candidates_the_search_goes_as_deep_as_its_bound(
    #[case] depth: usize,
    #[case] paths: &[&str],
) {
    let home = home();
    let got = candidates(
        &weave(),
        "on my desktop",
        &places(&home, &[]),
        &Bounds { depth, ..bounds() },
    );
    assert_eq!(got, found(&home, paths, false));
}

#[test]
fn walk_candidates_a_search_out_of_time_stops_and_says_more() {
    let home = home();
    let got = candidates(
        &weave(),
        "on my desktop",
        &places(&home, &[]),
        &Bounds {
            millis: 0,
            ..bounds()
        },
    );
    assert_eq!(got, found(&home, &[], true));
}

#[rstest]
#[case::at_its_bytes(0, &["HERE/work/w.stol.json"])]
#[case::over_its_bytes(1, &[])]
fn walk_candidates_a_path_over_its_bytes_is_left_out(#[case] under: usize, #[case] paths: &[&str]) {
    let home = home();
    let longest = home.here("HERE/work/w.stol.json").len();
    let got = candidates(
        &weave(),
        "the w one",
        &places(&home, &["work"]),
        &Bounds {
            path_bytes: longest - under,
            ..bounds()
        },
    );
    assert_eq!(got, found(&home, paths, false));
}

#[test]
fn walk_candidates_a_link_is_not_followed() {
    let home = home();
    std::os::unix::fs::symlink(
        home.root().join("work"),
        home.root().join("person/Documents/link"),
    )
    .expect("a link");
    let got = candidates(&weave(), "in documents", &places(&home, &[]), &bounds());
    assert_eq!(
        got,
        found(&home, &["HERE/person/Documents/doc.stol.json"], false)
    );
}

/// `WALK-candidates`: for a folder, the place itself and the folders under
/// it, a hidden one passed over.
#[test]
fn walk_candidates_for_a_folder_the_place_and_the_folders_under_it_are_found() {
    let home = home();
    let got = candidates(
        &Form::Folder,
        "the one on my desktop",
        &places(&home, &[]),
        &bounds(),
    );
    assert_eq!(
        got,
        found(
            &home,
            &[
                "HERE/person/Desktop",
                "HERE/person/Desktop/a",
                "HERE/person/Desktop/a/b",
                "HERE/person/Desktop/a/b/c"
            ],
            false
        )
    );
}

#[test]
fn walk_candidates_an_answer_that_is_a_folder_is_the_one_candidate_for_a_folder() {
    let home = home();
    let got = candidates(
        &Form::Folder,
        "~/Desktop",
        &places(&home, &["work"]),
        &bounds(),
    );
    assert_eq!(got, found(&home, &["HERE/person/Desktop"], false));
}
