// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A `PATH` taken apart, and a program found on it, as a shell of this
//! system would (`thread_flow_system::find_program`; `design/seams/system.md`).
//! Nothing here reads the disk: a test says which files are there.
//!
//! The same tests on every system. A `PATH` is written as this system writes
//! one (`std::env::join_paths`), and a program is named as this system names
//! one (`std::env::consts::EXE_SUFFIX`); a disk that ignores the case of a
//! name, as Windows' does, answers here, since no two names in these tests
//! differ only by case. What only Windows does, a script found by its bare
//! name under an ending `PATHEXT` names, is in the module `on_windows` here.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::env::consts::EXE_SUFFIX;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use thread_flow_system::find_program;

/// The `PATH` of these folders.
fn path(folders: &[&str]) -> OsString {
    std::env::join_paths(folders).expect("the folders make a PATH")
}

/// `name` as this system names the program's file.
fn named(name: &str) -> String {
    format!("{name}{EXE_SUFFIX}")
}

/// A path as these tests compare it: `/` between its parts, in lowercase.
fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// What `find_program` finds for `name` on the `PATH` of `folders`, when the
/// files `there` are on the disk.
fn find(name: &str, folders: &[&str], there: &[String]) -> Option<String> {
    let there: BTreeSet<String> = there.iter().map(|file| file.to_lowercase()).collect();
    find_program(name, path(folders), &|candidate| {
        there.contains(&shown(candidate))
    })
    .as_deref()
    .map(shown)
}

#[test]
fn a_name_holding_a_separator_is_itself_when_it_is_a_file() {
    let file = named("/opt/node/bin/node");
    assert_eq!(
        find("/opt/node/bin/node", &["/usr/bin"], std::slice::from_ref(&file)),
        Some(file)
    );
}

#[test]
fn a_name_holding_a_separator_is_not_found_when_it_is_no_file() {
    assert_eq!(
        find(
            "/opt/node/bin/node",
            &["/usr/bin"],
            &[named("/usr/bin/node")]
        ),
        None
    );
}

#[test]
fn a_relative_name_holding_a_separator_is_not_looked_for_on_the_path() {
    assert_eq!(find("bin/node", &["/usr"], &[named("/usr/bin/node")]), None);
}

#[test]
fn a_relative_name_holding_a_separator_is_itself_when_it_is_a_file() {
    let file = named("./node");
    assert_eq!(find("./node", &["/usr/bin"], std::slice::from_ref(&file)), Some(file));
}

#[test]
fn a_name_holding_a_backslash_is_not_looked_for_on_the_path() {
    assert_eq!(
        find("bin\\node", &["/usr"], &[named("/usr/bin/node")]),
        None
    );
}

#[test]
fn a_bare_name_is_found_in_a_folder_of_the_path() {
    let file = named("/opt/bin/node");
    assert_eq!(
        find("node", &["/usr/bin", "/opt/bin"], std::slice::from_ref(&file)),
        Some(file)
    );
}

#[test]
fn a_bare_name_is_found_in_the_first_folder_of_the_path_that_holds_it() {
    assert_eq!(
        find(
            "node",
            &["/a", "/b", "/c"],
            &[named("/c/node"), named("/b/node")]
        ),
        Some(named("/b/node"))
    );
}

#[test]
fn a_bare_name_that_is_nowhere_on_the_path_is_not_found() {
    assert_eq!(
        find("node", &["/usr/bin", "/bin"], &[named("/opt/bin/node")]),
        None
    );
}

#[test]
fn a_bare_name_is_not_found_on_an_empty_path() {
    assert_eq!(find("node", &[], &[named("node"), named("/node")]), None);
}

/// A name given with an ending is the file's whole name, on every system.
#[test]
fn a_name_with_an_ending_is_found_as_it_is() {
    assert_eq!(
        find(
            "node.cmd",
            &["/opt/bin"],
            &[String::from("/opt/bin/node.cmd")]
        ),
        Some(String::from("/opt/bin/node.cmd"))
    );
}

/// The folders of the `PATH` that were asked about, in order, once each.
fn folders_asked(asked: &RefCell<Vec<PathBuf>>) -> Vec<String> {
    let mut folders: Vec<String> = Vec::new();
    asked
        .borrow()
        .iter()
        .filter_map(|file| file.parent().map(shown))
        .for_each(|folder| {
            if folders.last() != Some(&folder) {
                folders.push(folder);
            }
        });
    folders
}

#[test]
fn an_empty_folder_of_the_path_is_skipped_and_never_asked_about() {
    let asked = RefCell::new(Vec::new());
    let found = find_program("node", path(&["", "/a", "", "/b", ""]), &|candidate| {
        asked.borrow_mut().push(candidate.to_path_buf());
        false
    });
    assert_eq!(
        (found, folders_asked(&asked)),
        (None, vec![String::from("/a"), String::from("/b")])
    );
}

#[test]
fn the_folders_after_the_one_that_holds_the_name_are_not_asked_about() {
    let asked = RefCell::new(Vec::new());
    let wanted = named("/b/node");
    let found = find_program("node", path(&["/a", "/b", "/c"]), &|candidate| {
        asked.borrow_mut().push(candidate.to_path_buf());
        shown(candidate) == wanted
    });
    assert_eq!(
        (found.as_deref().map(shown), folders_asked(&asked)),
        (Some(wanted), vec![String::from("/a"), String::from("/b")])
    );
}

/// What Windows alone does: a name without an ending is found under each
/// ending `PATHEXT` names, a script's among them, and a file of the bare
/// name is no program.
#[cfg(windows)]
mod on_windows {
    use super::find;

    #[test]
    fn a_script_is_found_by_its_bare_name() {
        assert_eq!(
            find("npm", &["/opt/bin"], &[String::from("/opt/bin/npm.cmd")]),
            Some(String::from("/opt/bin/npm.cmd"))
        );
    }

    #[test]
    fn a_file_of_the_bare_name_alone_is_no_program() {
        assert_eq!(
            find("npm", &["/opt/bin"], &[String::from("/opt/bin/npm")]),
            None
        );
    }
}
