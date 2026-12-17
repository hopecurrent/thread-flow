// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A file only this account reads: made so, and whether one is
//! (`design/seams/system.md`; `PROG-token`, `PROG-env-file`, `LOG-folder`).
//! The same tests on every system.

mod common;

use std::io::{ErrorKind, Write as _};

use common::Scratch;
use thread_flow_system::{how_to_make_private, is_private, make_private_file, make_private_folder};

/// A file made private is private, and holds what was written to it.
#[test]
fn a_file_made_private_is_private() {
    let scratch = Scratch::new("private-file");
    let file = scratch.join("token");

    make_private_file(&file)
        .expect("the file is made")
        .write_all(b"a made-up token")
        .expect("written");

    assert_eq!(
        (
            is_private(&file).ok(),
            std::fs::read(&file).expect("the file is there")
        ),
        (Some(true), b"a made-up token".to_vec())
    );
}

/// A file made as any file is made is open to the other accounts.
#[test]
fn a_file_made_as_any_file_is_not_private() {
    let scratch = Scratch::new("private-normal");
    let file = scratch.join("open");
    std::fs::write(&file, b"x").expect("written as any file is");

    let private = is_private(&file).ok();

    assert_eq!(private, Some(false));
}

/// A file already there is never taken over.
#[test]
fn a_private_file_is_never_made_over_one_that_is_there() {
    let scratch = Scratch::new("private-there");
    let file = scratch.join("there");
    std::fs::write(&file, b"kept").expect("written");

    let made = make_private_file(&file).map(drop).map_err(|err| err.kind());

    assert_eq!(
        (made, std::fs::read(&file).expect("the file is there")),
        (Err(ErrorKind::AlreadyExists), b"kept".to_vec())
    );
}

/// Whether a file that is not there is private is not said.
#[test]
fn whether_a_missing_file_is_private_is_an_error() {
    let scratch = Scratch::new("private-missing");

    let said = is_private(&scratch.join("missing")).map_err(|err| err.kind());

    assert_eq!(said, Err(ErrorKind::NotFound));
}

/// A folder made private, with the folders above it, holds files that are
/// private as they are made, as any file is.
#[test]
fn a_file_made_in_a_private_folder_is_private() {
    let scratch = Scratch::new("private-folder");
    let folder = scratch.join("above").join("logs");
    make_private_folder(&folder).expect("the folder is made");

    std::fs::write(folder.join("today.jsonl"), b"a line\n").expect("written as any file is");

    assert_eq!(is_private(&folder.join("today.jsonl")).ok(), Some(true));
}

/// A folder made private twice is no fault.
#[test]
fn a_private_folder_made_again_is_no_fault() {
    let scratch = Scratch::new("private-folder-twice");
    let folder = scratch.join("logs");
    make_private_folder(&folder).expect("the folder is made");

    let again = make_private_folder(&folder).map_err(|err| err.kind());

    assert_eq!(again, Ok(()));
}

/// What a person types to make a file private names the file.
#[test]
fn how_to_make_a_file_private_names_the_file() {
    let scratch = Scratch::new("private-how");
    let file = scratch.join("env");

    let words = how_to_make_private(&file);

    assert!(words.contains(&file.display().to_string()), "{words}");
}
