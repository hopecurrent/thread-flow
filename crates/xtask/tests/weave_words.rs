// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The app's specs state no weave word. A weave says its own runs, its own
//! settings, and its own token, and those three words live with the weave, not
//! in the app's spec. This test reads every Markdown file under `specs/` and
//! fails on each `WEAVE-runs`, `WEAVE-env`, and `WEAVE-token` it names, with the
//! file and the line.

use std::path::{Path, PathBuf};

/// The weave words the app's specs must not state. Each is a whole id, so a
/// longer id that opens with one, such as `WEAVE-runs-start`, is a different
/// word and not one of these.
const WEAVE_WORDS: &[&str] = &["WEAVE-runs", "WEAVE-env", "WEAVE-token"];

/// The specs folder, under the workspace's root.
const SPECS: &str = "specs";

/// The workspace's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace has a root")
}

/// Every Markdown file under `specs/`, sorted.
fn spec_files() -> Vec<PathBuf> {
    let specs = root().join(SPECS);
    let mut found: Vec<PathBuf> = std::fs::read_dir(&specs)
        .expect("the specs folder is there")
        .map_while(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| path.extension().is_some_and(|kind| kind == "md"))
        .collect();
    found.sort();
    found
}

/// `word` at byte `at` in `line` is a whole id when neither neighbour is a
/// letter, a digit, `_`, or `-`. A longer id that opens with one is another
/// word, while a word alone between backticks is this one.
fn whole(line: &str, at: usize, word: &str) -> bool {
    let is_id = |byte: Option<&u8>| match byte {
        Some(byte) => byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-',
        None => false,
    };
    let before = if at == 0 {
        None
    } else {
        line.as_bytes().get(at - 1)
    };
    let after = line.as_bytes().get(at + word.len());
    !is_id(before) && !is_id(after)
}

/// Each place in the file at `path`, the source shown under `shown`, that
/// names a weave word, as `FILE:LINE: WORD` with the line's own text.
fn named(path: &Path, shown: &str) -> Vec<String> {
    let text = std::fs::read_to_string(path).expect("a specs file reads");
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        for word in WEAVE_WORDS {
            let mut from = 0;
            while let Some(at) = line[from..].find(word) {
                let at = from + at;
                if whole(line, at, word) {
                    found.push(format!("{shown}:{}: {word}: {}", index + 1, line.trim()));
                }
                from = at + word.len();
            }
        }
    }
    found
}

/// The app's specs state no weave word.
#[test]
fn the_apps_specs_state_no_weave_word() {
    let root = root();
    let mut found = Vec::new();
    for path in spec_files() {
        let shown = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        found.extend(named(&path, &shown));
    }

    assert!(
        found.is_empty(),
        "the app's specs state a weave's own words, which belong to the weave:\n{}\n\
         A weave states its own runs, its own settings, and its own token; the app's spec must not.",
        found.join("\n")
    );
}

/// The check reads the specs and finds the app's own words in them, so a check
/// that read nothing does not pass for one that found no weave word.
#[test]
fn the_check_reads_the_specs() {
    let files = spec_files();
    assert!(
        files.len() >= 10,
        "the check read {} specs file(s), fewer than the specs folder holds",
        files.len()
    );

    let mut text = String::new();
    for path in &files {
        text.push_str(&std::fs::read_to_string(path).expect("a specs file reads"));
    }
    assert!(
        text.contains("WEAVE-kind"),
        "the check read no spec that states the app's own words"
    );
}
