// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The core holds no tree policy (decision 0034;
//! `design/notes/2026-12-22-the-tree-leaves-the-app.md`, rule R1): no function
//! chooses which tree a run works in. This test reads
//! `crates/service/src/core.rs` and fails on every function that chooses a
//! tree, with the file, the line and the form.
//!
//! The source is read with its comments and string literals cut out, so a form
//! that only appears inside one is no code.

use std::path::{Path, PathBuf};

/// The file the check reads, under the workspace's root.
const READ: &str = "crates/service/src/core.rs";

/// The functions that choose a tree: the policy decision 0034 takes out of the
/// core. `folder_for` chose which tree a run works in — the folder a card's
/// evidence named, else the registered folder that held the working folder,
/// else the only folder there was; `audit_folder` chose one for an auditor by
/// the same policy. A function that picks a tree has no business in the core.
const POLICY: &[&str] = &["folder_for", "audit_folder"];

/// A function the core keeps: it works on the one tree it is given, and
/// chooses none among several. The check reads it, so a check that read
/// nothing would not pass for one that found nothing.
const KEPT: &str = "the_folder";

/// What a reader of the source is inside of.
enum Inside {
    /// Plain code.
    Code,
    /// A line comment, up to the line's end.
    Line,
    /// A block comment, as many deep as it is nested.
    Block(usize),
    /// A string literal.
    Text,
}

/// `source` with every comment and string literal cut out, its line breaks
/// kept so a line number still counts the file's own lines.
fn code_of(source: &str) -> String {
    let mut kept = String::new();
    let mut inside = Inside::Code;
    let mut escapes = false;
    let mut chars = source.chars().peekable();
    while let Some(here) = chars.next() {
        if here == '\n' {
            kept.push('\n');
            if matches!(inside, Inside::Line) {
                inside = Inside::Code;
            }
            continue;
        }
        match inside {
            Inside::Code => match here {
                '/' if chars.peek() == Some(&'/') => {
                    chars.next();
                    inside = Inside::Line;
                }
                '/' if chars.peek() == Some(&'*') => {
                    chars.next();
                    inside = Inside::Block(1);
                }
                '"' => {
                    escapes = false;
                    inside = Inside::Text;
                }
                _ => kept.push(here),
            },
            Inside::Line => {}
            Inside::Block(depth) => {
                if here == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    inside = if depth == 1 {
                        Inside::Code
                    } else {
                        Inside::Block(depth - 1)
                    };
                } else if here == '/' && chars.peek() == Some(&'*') {
                    chars.next();
                    inside = Inside::Block(depth + 1);
                }
            }
            Inside::Text => {
                if escapes {
                    escapes = false;
                } else if here == '\\' {
                    escapes = true;
                } else if here == '"' {
                    inside = Inside::Code;
                }
            }
        }
    }
    kept
}

/// Whether `name` stands in `line` as a whole word: not part of a longer
/// identifier, so `folder_for` is caught and `folder_former` is not.
fn names(line: &str, name: &str) -> bool {
    let word = |here: Option<char>| here.is_some_and(|here| here.is_alphanumeric() || here == '_');
    let mut from = 0;
    while let Some(at) = line[from..].find(name) {
        let start = from + at;
        let end = start + name.len();
        if !word(line[..start].chars().next_back()) && !word(line[end..].chars().next()) {
            return true;
        }
        from = end;
    }
    false
}

/// Each place in `text`, the source of the file at `shown`, where a function
/// chooses a tree, as `FILE:LINE: FORM`.
fn choosers(shown: &str, text: &str) -> Vec<String> {
    let code = code_of(text);
    let mut found = Vec::new();
    for (index, line) in code.lines().enumerate() {
        for name in POLICY {
            if names(line, name) {
                found.push(format!("{shown}:{}: `{name}` chooses a tree", index + 1));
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

/// Decision 0034, rule R1: the core chooses no tree.
#[test]
fn the_core_chooses_no_tree() {
    let text = std::fs::read_to_string(root().join(READ)).expect("the core is there");
    let found = choosers(READ, &text);

    assert!(
        found.is_empty(),
        "the core chooses a tree in {} places:\n{}",
        found.len(),
        found.join("\n")
    );
}

/// The check reads the core and finds it working on the one tree it is given,
/// so a check that read nothing would not pass for one that found nothing.
#[test]
fn the_check_reads_the_core_and_finds_it_working_on_a_tree() {
    let text = std::fs::read_to_string(root().join(READ)).expect("the core is there");

    assert!(
        code_of(&text).lines().any(|line| names(line, KEPT)),
        "{READ} does not name `{KEPT}`"
    );
}

/// The forms the check must catch, each planted in a text of its own, and what
/// it says of each: the line it starts on, and the form.
const PLANTED: &[(&str, &str)] = &[
    (
        "fn folder_for(&self, board: &Board, id: TaskId) -> Option<Folder> {}\n",
        "x.rs:1: `folder_for` chooses a tree",
    ),
    (
        "let folder = self.audit_folder();\n",
        "x.rs:1: `audit_folder` chooses a tree",
    ),
    (
        "fn f() {}\nfn folder_for(&self) {}\n",
        "x.rs:2: `folder_for` chooses a tree",
    ),
];

/// Rule R1: each form the check must catch, planted, is caught where it
/// starts, and told as that form.
#[test]
fn each_planted_policy_is_caught() {
    let missed: Vec<String> = PLANTED
        .iter()
        .filter_map(|(text, said)| {
            let caught = choosers("x.rs", text);
            (caught.first().map(String::as_str) != Some(*said))
                .then(|| format!("planted `{said}` and the check said {caught:?}"))
        })
        .collect();

    assert!(
        missed.is_empty(),
        "{} planted forms went uncaught:\n{}",
        missed.len(),
        missed.join("\n")
    );
}

/// What only looks like the policy is not caught: a name in a comment or a
/// string, and a name as part of a longer identifier.
const NOT_PLANTED: &[&str] = &[
    "// fn folder_for chooses a tree\nfn f() {}\n",
    "/* audit_folder picks one */\nfn f() {}\n",
    "fn f() -> &'static str { \"folder_for\" }\n",
    "fn folder_former() {}\n",
    "fn folder_for_audit() {}\n",
    "fn f() { let audit_folders = 1; }\n",
];

/// Rule R1: what only looks like the policy is not caught, so the check finds
/// what is there and nothing else.
#[test]
fn what_only_looks_like_the_policy_is_not_caught() {
    let caught: Vec<String> = NOT_PLANTED
        .iter()
        .flat_map(|text| choosers("x.rs", text))
        .collect();

    assert_eq!(caught, Vec::<String>::new());
}
