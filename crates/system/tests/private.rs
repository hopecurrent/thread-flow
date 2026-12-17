// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A file only this account reads: made so, opened only when it is so, and
//! whether one is (`design/seams/system.md`; `PROG-token`, `PROG-env-file`,
//! `LOG-folder`; decision 0026). The same tests on every system; what one
//! system alone does is in `windows.rs` and `unix.rs` beside this file.
//!
//! A folder "shared" here is one in which a file made the ordinary way is
//! open to other accounts (`thread_flow_testkit::place::shared_folder`): the
//! system's temporary folder is not one on Windows, where only this account,
//! the administrators and the system may open what is made in it.

mod common;

use std::io::{ErrorKind, Read as _, Write as _};

use common::Scratch;
use thread_flow_system::{
    NotPrivate, is_private, make_new_private_folder, make_private_file, make_private_folder,
    open_private_file,
};
use thread_flow_testkit::place::shared_folder;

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

/// A file made the ordinary way in a shared folder is open to the other
/// accounts.
#[test]
fn a_file_made_as_any_file_in_a_shared_folder_is_not_private() {
    let scratch = Scratch::new("private-normal");
    let shared = scratch.join("shared");
    shared_folder(&shared);
    let file = shared.join("open");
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

/// A folder made private, with the folders above it, is private, and so is
/// each folder it made above it.
#[test]
fn a_folder_made_private_is_private_with_the_folders_it_made_above_it() {
    let scratch = Scratch::new("private-folder");
    let above = scratch.join("above");
    let folder = above.join("logs");

    make_private_folder(&folder).expect("the folder is made");

    assert_eq!(
        (is_private(&above).ok(), is_private(&folder).ok()),
        (Some(true), Some(true))
    );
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

/// `LOG-folder`: a shared folder that is there is narrowed to this account
/// when it is made private.
#[test]
fn a_shared_folder_that_is_there_is_narrowed() {
    let scratch = Scratch::new("private-narrowed");
    let folder = scratch.join("data");
    shared_folder(&folder);
    let before = is_private(&folder).ok();

    make_private_folder(&folder).expect("the folder is narrowed");

    assert_eq!(
        (before, is_private(&folder).ok()),
        (Some(false), Some(true))
    );
}

/// A new private folder is private.
#[test]
fn a_new_private_folder_is_private() {
    let scratch = Scratch::new("private-new-folder");
    let folder = scratch.join("dumps");

    make_new_private_folder(&folder).expect("the folder is made");

    assert_eq!(is_private(&folder).ok(), Some(true));
}

/// A new private folder is never made over one that is there.
#[test]
fn a_new_private_folder_is_never_made_over_one_that_is_there() {
    let scratch = Scratch::new("private-new-there");
    let folder = scratch.join("dumps");
    std::fs::create_dir(&folder).expect("the folder is made the ordinary way");

    let made = make_new_private_folder(&folder).map_err(|err| err.kind());

    assert_eq!(made, Err(ErrorKind::AlreadyExists));
}

/// A new private folder needs the folder above it.
#[test]
fn a_new_private_folder_is_not_made_where_the_folder_above_is_missing() {
    let scratch = Scratch::new("private-new-above");

    let made =
        make_new_private_folder(&scratch.join("missing").join("dumps")).map_err(|err| err.kind());

    assert_eq!(made, Err(ErrorKind::NotFound));
}

/// A private file is opened, and reads what was written to it.
#[test]
fn a_private_file_is_opened_and_read() {
    let scratch = Scratch::new("private-open");
    let file = scratch.join("token");
    make_private_file(&file)
        .expect("the file is made")
        .write_all(b"a made-up token")
        .expect("written");
    let mut read = String::new();

    open_private_file(&file)
        .expect("the file is opened")
        .read_to_string(&mut read)
        .expect("read");

    assert_eq!(read, "a made-up token");
}

/// Opening a file that is not there says so.
#[test]
fn opening_a_missing_private_file_is_not_found() {
    let scratch = Scratch::new("private-open-missing");

    let opened = open_private_file(&scratch.join("missing")).map_err(|err| err.kind());

    assert_eq!(opened.map(drop), Err(ErrorKind::NotFound));
}

/// `PROG-env-file`: a file made the ordinary way in a shared folder is not
/// opened: the refusal is `PermissionDenied`, holds why, names the file, and
/// has the line a person runs to make it private, which names the file too.
#[test]
fn a_file_others_can_open_is_refused_with_the_line_that_mends_it() {
    let scratch = Scratch::new("private-open-refused");
    let shared = scratch.join("shared");
    shared_folder(&shared);
    let file = shared.join("env");
    std::fs::write(&file, b"A_KEY=made-up").expect("written as any file is");
    let named = file.display().to_string();

    let err = open_private_file(&file).expect_err("the file is refused");

    let not = NotPrivate::of(&err).expect("the refusal says why");
    assert_eq!(
        (
            err.kind(),
            not.reason().contains(&named),
            not.fix().map(|fix| fix.contains(&named))
        ),
        (ErrorKind::PermissionDenied, true, Some(true))
    );
}

/// What a refusal says to a person is its reason, then the line to run.
#[test]
fn a_refusal_says_its_reason_then_the_line_to_run() {
    let scratch = Scratch::new("private-said");
    let shared = scratch.join("shared");
    shared_folder(&shared);
    let file = shared.join("env");
    std::fs::write(&file, b"A_KEY=made-up").expect("written as any file is");

    let err = open_private_file(&file).expect_err("the file is refused");

    let not = NotPrivate::of(&err).expect("the refusal says why");
    assert_eq!(
        err.to_string(),
        format!(
            "{}. Run: {}",
            not.reason(),
            not.fix().expect("a line mends it")
        )
    );
}
