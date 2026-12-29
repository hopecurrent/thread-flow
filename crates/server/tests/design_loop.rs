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
use thread_flow_server::design_loop::{WEAVECODE, folder, lay_out, place};

/// The copy of the weave in this tree: the place when no folder is named.
fn in_this_tree() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../weaves/design-loop")
}

/// The place is the folder a person names (`THREAD_FLOW_DESIGN_LOOP`), or,
/// with none named, the copy in this tree (`WEAVE-builtin`). The value is
/// pinned: an empty or defaulted place is not the place.
#[test]
fn the_place_is_the_folder_named_or_the_copy_in_this_tree() {
    match std::env::var_os("THREAD_FLOW_DESIGN_LOOP") {
        Some(named) => assert_eq!(place(), PathBuf::from(named)),
        None => assert_eq!(place(), in_this_tree()),
    }
}

/// `lay_out` reads each file from the place and writes it under the weave's
/// folder in the data folder, and answers that folder.
#[test]
fn lay_out_reads_each_file_from_the_place_and_writes_it_under_the_data_folder() {
    let scratch = Scratch::new("design-loop-lay-out");
    let data = scratch.join("data");
    let place = in_this_tree();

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
    let place = in_this_tree();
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
