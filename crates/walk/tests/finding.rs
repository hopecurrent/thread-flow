// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The places code can look (`WALK-places`) and the paths it finds there
//! (`WALK-candidates`), with each bound it keeps. The home is a scratch folder of the test's own,
//! never the person's.

mod common;

use common::{Scratch, tilde};
use rstest::rstest;
use thread_flow_walk::find::{Bounds, Found, Place, Places, candidates};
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

/// What a search for a weave's file at the place `named` finds.
fn search(home: &Scratch, folders: &[&str], named: &str, bounds: &Bounds) -> Found {
    let place = places(home, folders).named(&home.here(named));
    candidates(&weave(), &place.expect("the place is known"), bounds)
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
    let got = search(&home, &[], "desktop", &bounds());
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

/// `WALK-places`: what the model may name, in the order it is offered.
#[rstest]
#[case::a_home_and_a_folder(true, &["work"], &["desktop", "documents", "downloads", "work", "anywhere"])]
#[case::no_home(false, &["work"], &["work", "anywhere"])]
#[case::a_folder_twice(false, &["work", "person/../work"], &["work", "anywhere"])]
#[case::a_folder_named_as_a_place_is(true, &["Desktop", "Anywhere"], &["desktop", "documents", "downloads", "anywhere"])]
#[case::a_folder_with_no_name(false, &["work/.."], &["anywhere"])]
#[case::nothing(false, &[], &[])]
fn walk_places_the_homes_and_thread_flows_folders_are_offered_by_name(
    #[case] with_home: bool,
    #[case] folders: &[&str],
    #[case] names: &[&str],
) {
    let home = home();
    let known = places(&home, folders);
    let known = Places {
        home: known.home.filter(|_| with_home),
        ..known
    };
    let offered = known.offered();
    assert_eq!(
        offered
            .iter()
            .map(|place| place.name.as_str())
            .collect::<Vec<_>>(),
        names
    );
}

#[test]
fn walk_places_no_more_than_twenty_folders_are_offered_by_name() {
    let known = Places {
        home: None,
        folders: (0..21).map(|at| format!("/f{at}").into()).collect(),
    };
    let offered = known.offered();
    assert_eq!(
        (offered.len(), offered[20].roots.len()),
        (21, 21),
        "{offered:?}"
    );
}

/// `WALK-places`: a place is known by its offered name, letter case aside,
/// or by a folder's path, and by nothing else.
#[rstest]
#[case::the_desktop("desktop", Some(("desktop", "on your desktop".into(), "HERE/person/Desktop")))]
#[case::in_any_case(" Documents ", Some(("documents", "in your documents".into(), "HERE/person/Documents")))]
#[case::downloads_that_are_not_there("downloads", Some(("downloads", "in your downloads".into(), "HERE/person/Downloads")))]
#[case::a_folder_by_name("work", Some(("work", "in the folder work".into(), "HERE/work")))]
#[case::a_folder_by_its_path("HERE/person/Desktop/a", Some(("HERE/person/Desktop/a", format!("in {}", tilde("Desktop/a")), "HERE/person/Desktop/a")))]
#[case::a_folder_under_the_home("~/Desktop/a", Some(("HERE/person/Desktop/a", format!("in {}", tilde("Desktop/a")), "HERE/person/Desktop/a")))]
#[case::a_file("~/Desktop/notes.txt", None)]
#[case::a_path_that_is_not_there("/nowhere", None)]
#[case::a_path_that_is_not_absolute("src", None)]
#[case::a_word("attic", None)]
fn walk_places_a_place_is_known_by_its_name_or_by_a_folders_path(
    #[case] named: &str,
    #[case] known: Option<(&str, String, &str)>,
) {
    let home = home();
    let got = places(&home, &["work"]).named(&home.here(named));
    assert_eq!(
        got,
        known.map(|(name, label, root)| Place {
            name: home.here(name),
            label,
            roots: vec![home.here(root).into()],
        })
    );
}

/// `WALK-places`: every place at once, the folders Thread Flow works in
/// first.
#[test]
fn walk_candidates_anywhere_is_every_place_at_once() {
    let home = home();
    let got = search(&home, &["work"], "anywhere", &bounds());
    assert_eq!(
        got,
        found(
            &home,
            &[
                "HERE/work/w.stol.json",
                "HERE/person/Desktop/tiny.stol.json",
                "HERE/person/Documents/doc.stol.json",
                "HERE/person/Desktop/a/b/deep.stol.json"
            ],
            false
        )
    );
}

#[rstest]
#[case::named_twice(&["work", "work"])]
#[case::beside_one_that_is_not_there(&["missing", "work"])]
fn walk_candidates_a_folder_is_read_once_and_one_that_is_not_there_is_passed_over(
    #[case] folders: &[&str],
) {
    let home = home();
    let known = Places {
        home: None,
        ..places(&home, folders)
    };
    let place = known.named("anywhere").expect("every place");
    let got = candidates(&weave(), &place, &bounds());
    assert_eq!(got, found(&home, &["HERE/work/w.stol.json"], false));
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
    let got = search(
        &home,
        &[],
        "desktop",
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
    let got = search(&home, &[], "desktop", &Bounds { depth, ..bounds() });
    assert_eq!(got, found(&home, paths, false));
}

#[test]
fn walk_candidates_a_search_out_of_time_stops_and_says_more() {
    let home = home();
    let got = search(
        &home,
        &[],
        "desktop",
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
    let got = search(
        &home,
        &["work"],
        "work",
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
    thread_flow_testkit::place::link(
        home.root().join("work"),
        home.root().join("person/Documents/link"),
    )
    .expect("a link");
    let got = search(&home, &[], "documents", &bounds());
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
        &places(&home, &[]).named("desktop").expect("the desktop"),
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
