// SPDX-License-Identifier: LicenseRef-Proprietary
#![cfg_attr(not(unix), allow(missing_docs))]
#![cfg(unix)]
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What Unix alone does for a file only this account reads
//! (`design/seams/system.md`, "Why a file is not private"): the cause is
//! told by the mode, so it is always entries for others, and the line that
//! mends it is `chmod 600`. The tests every system shares are in
//! `private.rs`.

mod common;

use common::Scratch;
use thread_flow_system::{Cause, NotPrivate, open_private_file};
use thread_flow_testkit::place::shared_folder;

/// A file made the ordinary way, mode 0644, is refused as open to others,
/// and the line that mends it is `chmod 600` and the file.
#[test]
fn a_file_others_can_open_is_open_to_others_and_mended_by_chmod() {
    let scratch = Scratch::new("unix-cause");
    let shared = scratch.join("shared");
    shared_folder(&shared);
    let file = shared.join("env");
    std::fs::write(&file, b"A_KEY=made-up").expect("written as any file is");

    let err = open_private_file(&file).expect_err("the file is refused");

    let not = NotPrivate::of(&err).expect("the refusal says why");
    assert_eq!(
        (not.cause(), not.fix().map(str::to_owned)),
        (
            Cause::OpenToOthers,
            Some(format!("chmod 600 '{}'", file.display()))
        )
    );
}
