// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The repository's root holds only the Markdown that belongs there. A file
//! an agent leaves at the root as its own working record is not the
//! repository's, and this test fails on each one. A working record belongs in
//! `design/notes/`, not at the root.

use std::path::{Path, PathBuf};

/// The Markdown files the repository keeps at its root, and why each is
/// there. The list is what belongs, not what happens to be there today.
const BELONG: &[(&str, &str)] = &[
    ("README.md", "the repository's front page"),
    ("AGENTS.md", "what a session reads before touching anything"),
    ("USING.md", "how a person uses Thread Flow"),
    ("CODE_OF_CONDUCT.md", "the repository's conduct rules"),
    ("TESTING.md", "how Thread Flow writes its tests"),
    ("LANES.md", "the work board, a row for each lane"),
];

/// The workspace's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace has a root")
}

/// Every Markdown file at the root, by name, sorted.
fn markdown_at_the_root() -> Vec<String> {
    let root = root();
    let mut found: Vec<String> = std::fs::read_dir(&root)
        .expect("the root is there")
        .map_while(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".md"))
        .collect();
    found.sort();
    found
}

/// The root holds only the Markdown that belongs there.
#[test]
fn the_root_holds_only_the_markdown_that_belongs() {
    let stray: Vec<String> = markdown_at_the_root()
        .into_iter()
        .filter(|name| !BELONG.iter().any(|(belongs, _)| belongs == name))
        .collect();

    assert!(
        stray.is_empty(),
        "{} Markdown file(s) at the root do not belong there:\n{}\n\
         A working record belongs in design/notes/, not at the root.",
        stray.len(),
        stray.join("\n")
    );
}

/// Each file the list names is there, so the list holds no file that went.
#[test]
fn each_markdown_that_belongs_is_there() {
    let root = root();

    let gone: Vec<&str> = BELONG
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !root.join(name).is_file())
        .collect();

    assert_eq!(gone, Vec::<&str>::new());
}
