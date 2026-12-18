// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What a program started here needs of the environment
//! (`thread_flow_system::kept_environment`; `design/seams/system.md`;
//! `WEAVE-start-env`).

use std::ffi::OsString;

use thread_flow_system::{kept_environment, kept_names};

/// `WEAVE-start-env`: the search path is kept on every system.
#[test]
fn weave_start_env_the_search_path_is_kept_on_every_system() {
    assert!(kept_names().contains(&"PATH"), "{:?}", kept_names());
}

/// `WEAVE-start-env`: only the kept names that are set are handed on, with
/// their values, in the order the system keeps them; any other is left out.
#[test]
fn weave_start_env_only_the_kept_names_that_are_set_are_handed_on() {
    let env = |name: &str| match name {
        "PATH" => Some(OsString::from("/a/bin")),
        "NOT_KEPT" => Some(OsString::from("no")),
        _ => None,
    };

    let kept = kept_environment(&env);

    assert_eq!(kept, [("PATH", OsString::from("/a/bin"))]);
}
