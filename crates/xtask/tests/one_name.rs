// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The ports crate hands the place seam out under one name. This test reads
//! `crates/ports/src/lib.rs` and fails on every other name the seam is
//! exported under, with the line and the form: a module that re-exports the
//! seam from `crate::place`, a `pub use place` that is not the one braced
//! list, and a second `pub use place::{ … }`.
//!
//! The source is read with its comments and string literals cut out, so a
//! form that only appears inside one is no code.

use std::path::{Path, PathBuf};

/// The seam's module name: the one name the ports crate may give it.
const SEAM: &str = "place";

/// The file the check reads, under the workspace's root.
const READ: &str = "crates/ports/src/lib.rs";

/// `source` with every comment and string literal cut out, its line breaks
/// kept so a line number still counts the file's own lines.
fn code_of(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut kept = String::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                at += 2;
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                let mut depth = 1;
                at += 2;
                while at < bytes.len() && depth > 0 {
                    if bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'*') {
                        depth += 1;
                        at += 2;
                    } else if bytes[at] == b'*' && bytes.get(at + 1) == Some(&b'/') {
                        depth -= 1;
                        at += 2;
                    } else {
                        if bytes[at] == b'\n' {
                            kept.push('\n');
                        }
                        at += 1;
                    }
                }
            }
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    if bytes[at] == b'\\' {
                        at += 2;
                    } else {
                        if bytes[at] == b'\n' {
                            kept.push('\n');
                        }
                        at += 1;
                    }
                }
                at += 1;
            }
            _ => {
                let here = source[at..].chars().next().expect("a character");
                kept.push(here);
                at += here.len_utf8();
            }
        }
    }
    kept
}

/// Each place in `text`, the source of the file at `shown`, that exports the
/// seam under a name other than [`SEAM`], as `FILE:LINE: FORM`: a
/// `crate::place` path, a `pub use place` that is not the one braced list, and
/// a second `pub use place::{ … }`.
fn other_names(shown: &str, text: &str) -> Vec<String> {
    let code = code_of(text);
    let mut found = Vec::new();
    let mut re_exports = 0;
    for (index, line) in code.lines().enumerate() {
        let line = line.trim();
        let number = index + 1;
        if line.contains(&format!("crate::{SEAM}")) {
            found.push(format!(
                "{shown}:{number}: `crate::{SEAM}` re-exports the seam"
            ));
        }
        if let Some(rest) = line.strip_prefix(&format!("pub use {SEAM}")) {
            if rest.starts_with("::{") {
                re_exports += 1;
                if re_exports > 1 {
                    found.push(format!(
                        "{shown}:{number}: `pub use {SEAM}` names the seam a second time"
                    ));
                }
            } else {
                found.push(format!(
                    "{shown}:{number}: `pub use {SEAM}` re-exports the seam under another name"
                ));
            }
        }
    }
    found
}

/// The workspace's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace has a root")
}

/// The ports crate hands the place seam out under one name.
#[test]
fn the_ports_crate_names_the_place_seam_once() {
    let text = std::fs::read_to_string(root().join(READ)).expect("the ports crate's root is there");
    let found = other_names(READ, &text);

    assert!(
        found.is_empty(),
        "the ports crate exports the place seam under more than one name: {}",
        found.join("; ")
    );
}

/// The check reads the file and finds the seam named, so a check that read
/// nothing would not pass for one that found nothing.
#[test]
fn the_check_reads_the_ports_crate_and_finds_the_seam_named() {
    let text = std::fs::read_to_string(root().join(READ)).expect("the ports crate's root is there");

    assert!(
        text.contains(&format!("pub use {SEAM}::{{")),
        "{READ} does not re-export the seam as `pub use {SEAM}::{{ … }}`"
    );
}
