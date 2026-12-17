// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The folders the sandbox runtime a card's scripts run in may read: the
//! folder of Node's installation, and of the shell. Nothing here starts a
//! process or reads the disk. Finding a program on the `PATH` is the
//! system part's, and its tests are there (`crates/system/tests/path.rs`).

use std::path::{Path, PathBuf};
use thread_flow_server::sandbox::{prefix_of, shell_folders};

fn paths(texts: &[&str]) -> Vec<PathBuf> {
    texts.iter().map(PathBuf::from).collect()
}

// shell_folders.

#[test]
fn a_shell_reads_the_folder_it_is_in() {
    assert_eq!(
        shell_folders(Path::new("/usr/local/bin/bash"), None),
        paths(&["/usr/local/bin"])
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
        shell_folders(
            Path::new("/usr/local/bin/bash"),
            Some(Path::new("/usr/local/bin/bash")),
        ),
        paths(&["/usr/local/bin"])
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
