// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The design-loop weave read from a place (`WEAVE-builtin`): the place the
//! weave's words come from at run time, what `lay_out` writes and where, and
//! what happens when the place does not hold a file the weave names.

mod common;

use common::Scratch;
use std::fs;
use std::path::{Path, PathBuf};
use thread_flow_server::design_loop::{FILES, WEAVECODE, folder, lay_out, place};

/// A fixture place: a folder of the test's own holding every file the weave
/// is laid out with, built here rather than read from a tree, so the test
/// needs no weave in the tree (`WEAVE-builtin`).
fn fixture_place(scratch: &Scratch) -> PathBuf {
    thread_flow_testkit::scaffold::design_loop_place(&scratch.join("a-place-that-holds-the-weave"))
}

/// The committed fixture a browser test reads holds every file the weave is
/// laid out with, so the weave's file list and the fixture cannot drift.
#[test]
fn the_committed_fixture_holds_every_file_the_weave_is_laid_out_with() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/design-loop");
    for file in FILES {
        assert!(fixture.join(*file).is_file(), "the fixture holds {file}");
    }
}

/// The place is the folder a person names (`THREAD_FLOW_DESIGN_LOOP`). With
/// no place named it is the weave's own repository under the data folder, not
/// a copy in this tree: the app reads no weave from its own tree.
#[test]
fn the_place_is_the_folder_a_person_names_or_the_weaves_repository() {
    let data = Path::new("a/data/folder");
    match std::env::var_os("THREAD_FLOW_DESIGN_LOOP") {
        Some(named) if !named.is_empty() => {
            assert_eq!(place(data), PathBuf::from(named));
        }
        _ => assert_eq!(place(data), folder(data)),
    }
}

/// `lay_out` reads each file from the place and writes it under the weave's
/// folder in the data folder, and answers that folder.
#[test]
fn lay_out_reads_each_file_from_the_place_and_writes_it_under_the_data_folder() {
    let scratch = Scratch::new("design-loop-lay-out");
    let data = scratch.join("data");
    let place = fixture_place(&scratch);

    let laid = lay_out(&place, &data).expect("the weave is laid out");

    // The folder it answers is the weave's folder under the data folder.
    assert_eq!(laid, folder(&data));
    // The weave's file holds the place's words, not the build's.
    assert_eq!(
        fs::read(laid.join(WEAVECODE)).expect("the weave's file"),
        fs::read(place.join(WEAVECODE)).expect("the place's file")
    );
    // A command beside it is written too.
    assert!(laid.join("leaves/read-issue").is_file());
}

/// A file the person changed is put back to the place's words; a file that
/// already matches is left as it is, so its time stays.
#[test]
fn lay_out_puts_back_a_file_that_differs_and_leaves_one_that_matches() {
    let scratch = Scratch::new("design-loop-rewrite");
    let data = scratch.join("data");
    let place = fixture_place(&scratch);
    let laid = lay_out(&place, &data).expect("the weave is laid out");
    let file = laid.join(WEAVECODE);

    // The person edits the laid-out file.
    fs::write(&file, b"the person's own words").expect("the edit");
    lay_out(&place, &data).expect("laid out again");
    assert_eq!(
        fs::read(&file).expect("the weave's file"),
        fs::read(place.join(WEAVECODE)).expect("the place's file"),
        "a file that differs is put back to the place's words"
    );

    // A file that already matches keeps its time.
    let before = fs::metadata(&file)
        .expect("the file")
        .modified()
        .expect("a time");
    lay_out(&place, &data).expect("laid out once more");
    let after = fs::metadata(&file)
        .expect("the file")
        .modified()
        .expect("a time");
    assert_eq!(before, after, "a file that matches is left alone");
}

/// A place that does not hold a file the weave names fails, naming the file
/// and the place it looked in.
#[test]
fn lay_out_names_the_file_and_the_place_when_the_place_does_not_hold_it() {
    let scratch = Scratch::new("design-loop-absent");
    let data = scratch.join("data");
    let empty = scratch.join("a-place-with-no-weave");
    fs::create_dir_all(&empty).expect("the empty place");

    let err = lay_out(&empty, &data).expect_err("a place with no weave fails");
    let message = err.to_string();

    assert!(message.contains(WEAVECODE), "{message}");
    assert!(message.contains(&empty.display().to_string()), "{message}");
    assert!(message.contains("was not read"), "{message}");
}
