// SPDX-License-Identifier: LicenseRef-Proprietary
#![cfg_attr(not(unix), allow(missing_docs))]
#![cfg(unix)]
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What Unix alone does (`design/seams/system.md`): why a file is not
//! private is told by the mode, so it is always entries for others, and the
//! line that mends it is `chmod 600`; apps keep a person's data under
//! `HOME`, a Mac in Application Support and any other Unix by XDG
//! (`PROG-data-default`). The tests every system shares are in the files
//! beside this one.

mod common;

use std::path::PathBuf;

use common::Scratch;
use thread_flow_system::{Cause, NotPrivate, app_data_folder, open_private_file};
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

/// The environment of `pairs`, as `app_data_folder` reads one.
fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<std::ffi::OsString> {
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into())
    }
}

/// `APPDATA` does not stand in for `HOME`, which is the variable named
/// when nothing names a home.
#[test]
fn without_home_appdata_names_no_folder_of_apps_data() {
    let env = env_of(&[("APPDATA", "/a")]);

    assert_eq!(app_data_folder(&env), Err("HOME"));
}

/// An empty `HOME` counts as not set.
#[test]
fn an_empty_home_counts_as_not_set() {
    let env = env_of(&[("HOME", ""), ("XDG_DATA_HOME", "")]);

    assert_eq!(app_data_folder(&env), Err("HOME"));
}

/// On a Mac, apps keep a person's data in Application Support.
#[cfg(target_os = "macos")]
mod on_a_mac {
    use super::{PathBuf, app_data_folder, env_of};

    #[test]
    fn the_folder_of_apps_data_is_application_support() {
        let env = env_of(&[("HOME", "/Users/p")]);
        assert_eq!(
            app_data_folder(&env),
            Ok(PathBuf::from("/Users/p/Library/Application Support"))
        );
    }

    #[test]
    fn xdg_data_home_is_not_used() {
        let env = env_of(&[("HOME", "/Users/p"), ("XDG_DATA_HOME", "/x")]);
        assert_eq!(
            app_data_folder(&env),
            Ok(PathBuf::from("/Users/p/Library/Application Support"))
        );
    }
}

/// On any other Unix, apps keep a person's data by XDG.
#[cfg(not(target_os = "macos"))]
mod by_xdg {
    use super::{PathBuf, app_data_folder, env_of};

    #[test]
    fn the_folder_of_apps_data_is_xdg_data_home() {
        let env = env_of(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "/x/data")]);
        assert_eq!(app_data_folder(&env), Ok(PathBuf::from("/x/data")));
    }

    #[test]
    fn xdg_data_home_is_enough_without_home() {
        let env = env_of(&[("XDG_DATA_HOME", "/x/data")]);
        assert_eq!(app_data_folder(&env), Ok(PathBuf::from("/x/data")));
    }

    #[test]
    fn without_xdg_data_home_the_folder_is_under_local_share() {
        let env = env_of(&[("HOME", "/home/p")]);
        assert_eq!(
            app_data_folder(&env),
            Ok(PathBuf::from("/home/p/.local/share"))
        );
    }

    #[test]
    fn an_empty_xdg_data_home_counts_as_not_set() {
        let env = env_of(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "")]);
        assert_eq!(
            app_data_folder(&env),
            Ok(PathBuf::from("/home/p/.local/share"))
        );
    }
}
