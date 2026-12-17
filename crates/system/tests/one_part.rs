// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What differs by system is one part (decision 0025, points 1 and 6;
//! `design/seams/system.md`, invariant 1): this test reads the workspace's
//! Rust source, its tests among it, and fails on each line outside the part
//! that names a system, with the file and the line.
//!
//! A line names a system when, outside a comment, it holds one of
//! [`NAMES`]. The places allowed to are [`ALLOWED`], each with its reason;
//! nothing else is let through.

use std::path::{Path, PathBuf};

/// What names a system in Rust source: a configuration of one system, the
/// standard library's modules of one system, a program run from a system's
/// own folder, and the name of the system the program runs on.
const NAMES: &[&str] = &[
    "cfg(unix",
    "cfg(windows",
    "cfg!(unix",
    "cfg!(windows",
    "not(unix",
    "not(windows",
    "any(unix",
    "any(windows",
    "all(unix",
    "all(windows",
    "target_os",
    "target_family",
    "std::os::",
    "\"/bin/",
    "\"/usr/bin/",
    "consts::OS",
];

/// The places, under the workspace's root, that may name a system, and why.
const ALLOWED: &[(&str, &str)] = &[
    (
        "crates/system/",
        "the part itself, the one place that names a system (decision 0025, point 1)",
    ),
    (
        "app/src-tauri/src/one_system.rs",
        "what one system alone has in the shell, such as a Mac's login shell (decision 0025, point 1)",
    ),
    (
        "crates/testkit/src/program.rs",
        "a program a test can run, made from a script's text: the part's last row, kept in the \
         test kit until the part takes it as one file (decision 0025, point 2)",
    ),
    (
        "crates/testkit/src/place.rs",
        "a link, a folder this account may not write in, and a name that is no text, made as \
         each system makes them for a test, beside the program a test runs",
    ),
];

/// The folders, under the root, whose Rust source is read.
const READ: &[&str] = &["crates", "app/src-tauri", "tests"];

/// The workspace's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace has a root")
}

/// Every `.rs` file under `folder`, but in a build's own folders.
fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.map_while(Result::ok) {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "target" && name != "node_modules" && name != "gen" {
                sources(&path, found);
            }
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            found.push(path);
        }
    }
}

/// `path` under `root`, written with `/`.
fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Each line of the file at `shown` that names a system, as `FILE:LINE:
/// TEXT`, the text of a comment left out.
fn named_in(shown: &str, text: &str) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter_map(|(at, line)| {
            let code = line.split("//").next().unwrap_or_default();
            NAMES
                .iter()
                .any(|name| code.contains(name))
                .then(|| format!("{shown}:{}: {}", at + 1, line.trim()))
        })
        .collect()
}

/// Every line outside the allowed places that names a system.
fn named_outside_the_part() -> Vec<String> {
    let root = root();
    let mut files = Vec::new();
    READ.iter()
        .for_each(|folder| sources(&root.join(folder), &mut files));
    files.sort();
    files
        .iter()
        .map(|file| (shown(&root, file), file))
        .filter(|(shown, _)| !ALLOWED.iter().any(|(place, _)| shown.starts_with(place)))
        .flat_map(|(shown, file)| {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            named_in(&shown, &text)
        })
        .collect()
}

/// Decision 0025, point 6: no source outside the part names a system.
#[test]
fn no_source_outside_the_part_names_a_system() {
    let named = named_outside_the_part();

    assert!(
        named.is_empty(),
        "{} lines outside crates/system name a system:\n{}",
        named.len(),
        named.join("\n")
    );
}

/// The check reads the workspace: it finds the part's own files, which name
/// a system, so a check that read nothing would not pass for one that
/// found nothing.
#[test]
fn the_check_reads_the_part_and_finds_its_systems_named() {
    let root = root();
    let file = root.join("crates/system/src/lib.rs");

    let named = named_in(
        &shown(&root, &file),
        &std::fs::read_to_string(&file).expect("the part's root is there"),
    );

    assert!(!named.is_empty());
}

/// Each allowed place is there, so the list holds no place that went.
#[test]
fn each_allowed_place_is_there() {
    let root = root();

    let gone: Vec<&str> = ALLOWED
        .iter()
        .map(|(place, _)| *place)
        .filter(|place| !root.join(place).exists())
        .collect();

    assert_eq!(gone, Vec::<&str>::new());
}
