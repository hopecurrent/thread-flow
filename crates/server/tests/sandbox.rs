// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Finding Node for the sandbox runtime a card's scripts run in, as a shell
//! would, and the folder its installation lives in. Nothing here starts a
//! process or reads the disk.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use thread_flow_server::sandbox::{find_program, prefix_of, shell_folders};

fn paths(texts: &[&str]) -> Vec<PathBuf> {
    texts.iter().map(PathBuf::from).collect()
}

fn find(name: &str, path_var: &str, there: &[&str]) -> Option<PathBuf> {
    find_program(name, path_var, &|path| {
        there.iter().any(|file| Path::new(file) == path)
    })
}

#[test]
fn a_name_holding_a_separator_is_itself_when_it_is_a_file() {
    assert_eq!(
        find("/opt/node/bin/node", "/usr/bin", &["/opt/node/bin/node"]),
        Some(PathBuf::from("/opt/node/bin/node"))
    );
}

#[test]
fn a_name_holding_a_separator_is_not_found_when_it_is_no_file() {
    assert_eq!(
        find("/opt/node/bin/node", "/usr/bin", &["/usr/bin/node"]),
        None
    );
}

#[test]
fn a_relative_name_holding_a_separator_is_not_looked_for_on_the_path() {
    assert_eq!(find("bin/node", "/usr", &["/usr/bin/node"]), None);
}

#[test]
fn a_relative_name_holding_a_separator_is_itself_when_it_is_a_file() {
    assert_eq!(
        find("./node", "/usr/bin", &["./node"]),
        Some(PathBuf::from("./node"))
    );
}

#[test]
fn a_name_holding_a_backslash_is_not_looked_for_on_the_path() {
    assert_eq!(find("bin\\node", "/usr", &["/usr/bin\\node"]), None);
}

#[test]
fn a_bare_name_is_found_in_a_folder_of_the_path() {
    assert_eq!(
        find("node", "/usr/bin:/opt/bin", &["/opt/bin/node"]),
        Some(PathBuf::from("/opt/bin/node"))
    );
}

#[test]
fn a_bare_name_is_found_in_the_first_folder_of_the_path_that_holds_it() {
    assert_eq!(
        find("node", "/a:/b:/c", &["/c/node", "/b/node"]),
        Some(PathBuf::from("/b/node"))
    );
}

#[test]
fn a_bare_name_that_is_nowhere_on_the_path_is_not_found() {
    assert_eq!(find("node", "/usr/bin:/bin", &["/opt/bin/node"]), None);
}

#[test]
fn a_bare_name_is_not_found_on_an_empty_path() {
    assert_eq!(find("node", "", &["node", "/node"]), None);
}

#[test]
fn an_empty_folder_of_the_path_is_skipped_and_never_asked_about() {
    let asked = RefCell::new(Vec::new());
    let found = find_program("node", ":/a::/b:", &|path| {
        asked.borrow_mut().push(path.to_path_buf());
        false
    });
    assert_eq!(found, None);
    assert_eq!(*asked.borrow(), paths(&["/a/node", "/b/node"]));
}

#[test]
fn the_folders_after_the_one_that_holds_the_name_are_not_asked_about() {
    let asked = RefCell::new(Vec::new());
    let found = find_program("node", "/a:/b:/c", &|path| {
        asked.borrow_mut().push(path.to_path_buf());
        path == Path::new("/b/node")
    });
    assert_eq!(found, Some(PathBuf::from("/b/node")));
    assert_eq!(*asked.borrow(), paths(&["/a/node", "/b/node"]));
}

// shell_folders.

#[test]
fn a_shell_reads_the_folder_it_is_in() {
    assert_eq!(
        shell_folders(Path::new("/usr/bin/bash"), None),
        paths(&["/usr/bin"])
    );
}

#[test]
fn a_shell_reads_the_folder_its_resolved_program_is_in() {
    assert_eq!(
        shell_folders(
            Path::new("/home/me/.local/bin/bash"),
            Some(Path::new("/home/me/.local/opt/bash/bin/bash")),
        ),
        paths(&["/home/me/.local/bin", "/home/me/.local/opt/bash/bin"])
    );
}

#[test]
fn a_shell_whose_resolved_program_is_in_the_same_folder_reads_it_once() {
    assert_eq!(
        shell_folders(Path::new("/usr/bin/bash"), Some(Path::new("/usr/bin/bash")),),
        paths(&["/usr/bin"])
    );
}

#[test]
fn a_shell_with_no_folder_reads_nothing() {
    assert_eq!(
        shell_folders(Path::new("bash"), None),
        Vec::<PathBuf>::new()
    );
}

// prefix_of.

#[test]
fn the_prefix_of_a_node_program_is_two_folders_up() {
    assert_eq!(
        prefix_of(Path::new("/opt/node-22/bin/node")),
        Some(PathBuf::from("/opt/node-22"))
    );
}

#[test]
fn a_program_with_no_folder_above_its_own_has_no_prefix() {
    assert_eq!(prefix_of(Path::new("/")), None);
}

#[test]
fn a_bare_program_name_has_no_prefix() {
    assert_eq!(prefix_of(Path::new("node")), None);
}
