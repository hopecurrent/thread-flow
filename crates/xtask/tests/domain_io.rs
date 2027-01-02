// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The domain has no IO (decision 0009; `design/seams/domain.md`, non-goal 1):
//! this test reads the domain's manifest and its source and fails on each
//! dependency or import that reaches for IO, with the file, the line and the
//! form. The crate graph holds some of the boundary today, but nothing reports
//! the day a dependency is added; this check does.
//!
//! The manifest is read as its `[dependencies]` table alone, and held to
//! [`ALLOWED`]: the crates the domain may depend on, which are the ones that
//! perform no IO. A denylist cannot name every IO crate, so the manifest rule
//! is the allowlist `design/seams/domain.md` proposes. The source is read as
//! Rust's code, never as lines: a comment, a doc comment among them, is no code
//! and is passed over, and a string is its own text, so a name inside either is
//! no reach. What the source may not name is [`IO_CRATES`] and [`IO_MODULES`],
//! and it may name `std::io` only for the types in [`IO_TYPES`]: the domain
//! returns `io::Result` and builds `io::Error`, which name a type and open
//! nothing, while `std::io::Read` or `std::io::copy` reach for IO.
//!
//! The companion tests plant each reach in a text of their own and show it is
//! caught, plant what only looks like one and show it is not, and show the
//! check read the domain.

use std::path::{Path, PathBuf};

/// The crates the domain may depend on: the ones that perform no IO. The
/// domain's manifest holds these alone (`design/seams/domain.md:107-110`), so
/// any other dependency is a reach for IO.
const ALLOWED: &[&str] = &["serde", "serde_json"];

/// The crates that perform IO, which the domain's source must not name: the
/// name as the source writes it, and what it is (decision 0009).
const IO_CRATES: &[(&str, &str)] = &[
    (
        "thread_flow_ports",
        "the ports, one trait per outside thing",
    ),
    ("thread_flow_persistence", "the store's implementations"),
    ("tokio", "an async runtime's own IO"),
    ("async_std", "the async runtime's IO"),
];

/// The standard library's modules that open something, which the domain's
/// source must not name. `std::io` is held separately, to its types alone
/// ([`IO_TYPES`]): the domain uses `std::io::Error` as a type, which is no IO.
/// `std::time` is not here: the domain holds `SystemTime` and `Duration` as
/// values and reads no clock.
const IO_MODULES: &[&str] = &["std::fs", "std::net", "std::process", "std::env"];

/// The items under `std::io` that name a type rather than open something, and
/// so are no reach for IO: `Result` is the return type of a call that reads or
/// writes, and `Error` and `ErrorKind` are the type the domain builds and names.
const IO_TYPES: &[&str] = &["Error", "ErrorKind", "Result"];

/// The domain's manifest, under the workspace's root.
const MANIFEST: &str = "crates/domain/Cargo.toml";

/// The folder, under the workspace's root, whose Rust source is read.
const READ: &str = "crates/domain/src";

/// The workspace's root: the folder two above this crate's manifest.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the workspace has a root")
        .to_path_buf()
}

/// Every `.rs` file under `folder`, but in a build's own folders.
fn rust_files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![folder.to_path_buf()];
    while let Some(folder) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.map_while(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                let name = entry.file_name();
                if name != "target" && name != "node_modules" && name != "gen" {
                    todo.push(path);
                }
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// `path` under `root`, written with `/`.
fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The dependencies declared in `manifest`, the text of a `Cargo.toml`, as
/// `LINE: NAME`, but those under `[dependencies]` alone: a test may use the
/// store's fakes, so `[dev-dependencies]` is no reach.
fn dependencies(manifest: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut table = String::new();
    for (at, line) in manifest.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            table = trimmed.trim_matches(|c| c == '[' || c == ']').to_string();
        } else if table == "dependencies"
            && let Some((key, _)) = trimmed.split_once('=')
        {
            let name = key.trim().split('.').next().unwrap_or("").trim();
            if !name.is_empty() {
                found.push((at + 1, name.to_string()));
            }
        }
    }
    found
}

/// Each dependency in the domain's manifest that performs IO, as
/// `FILE:LINE: the dependency NAME`.
fn reaching_in_manifest(shown: &str, manifest: &str) -> Vec<String> {
    dependencies(manifest)
        .into_iter()
        .filter(|(_, name)| !ALLOWED.contains(&name.as_str()))
        .map(|(line, name)| format!("{shown}:{line}: the dependency `{name}`"))
        .collect()
}

/// The code of `source`, one string per line, with comments and the text of
/// strings and characters left out, so a name in a comment or a string is no
/// code and a name in code keeps its line.
fn code_of(source: &str) -> Vec<String> {
    /// What the reader is inside.
    #[derive(Clone, Copy)]
    enum Inside {
        Code,
        Line,
        Block(usize),
    }
    let chars: Vec<char> = source.chars().collect();
    let mut lines = vec![String::new()];
    let mut inside = Inside::Code;
    let mut at = 0;
    let peek = |at: usize| chars.get(at).copied();
    while at < chars.len() {
        let here = chars[at];
        match inside {
            Inside::Line => {
                if here == '\n' {
                    inside = Inside::Code;
                    lines.push(String::new());
                }
                at += 1;
            }
            Inside::Block(depth) => {
                if here == '/' && peek(at + 1) == Some('*') {
                    inside = Inside::Block(depth + 1);
                    at += 2;
                } else if here == '*' && peek(at + 1) == Some('/') {
                    inside = if depth == 1 {
                        Inside::Code
                    } else {
                        Inside::Block(depth - 1)
                    };
                    at += 2;
                } else {
                    if here == '\n' {
                        lines.push(String::new());
                    }
                    at += 1;
                }
            }
            Inside::Code => {
                if here == '/' && peek(at + 1) == Some('/') {
                    inside = Inside::Line;
                    at += 2;
                } else if here == '/' && peek(at + 1) == Some('*') {
                    inside = Inside::Block(1);
                    at += 2;
                } else if let Some(after) = string_end(&chars, at) {
                    for _ in 0..chars[at..after].iter().filter(|c| **c == '\n').count() {
                        lines.push(String::new());
                    }
                    at = after;
                } else if here == '\'' {
                    at = after_char(&chars, at);
                } else if here == '\n' {
                    lines.push(String::new());
                    at += 1;
                } else {
                    lines.last_mut().expect("a line").push(here);
                    at += 1;
                }
            }
        }
    }
    lines
}

/// The place after the character or lifetime's name that starts at the `'`
/// at `at`: `'x'`, `'\n'`, or a lifetime `'a`.
fn after_char(chars: &[char], at: usize) -> usize {
    let next = |at: usize| chars.get(at).copied().unwrap_or('\0');
    if next(at + 1) == '\\' {
        let mut end = at + 2;
        while end < chars.len() && chars[end] != '\'' {
            end += 1;
        }
        end + 1
    } else if next(at + 2) == '\'' {
        at + 3
    } else {
        at + 1
    }
}

/// The place after the string that starts at `at`, when one does: a string
/// is plain (`"…"`), raw (`r"…"`, `r#"…"#`), and may be of bytes or for C.
fn string_end(chars: &[char], at: usize) -> Option<usize> {
    let mut open = at;
    if matches!(chars.get(open), Some('b' | 'c')) {
        open += 1;
    }
    let raw = chars.get(open) == Some(&'r');
    if raw {
        open += 1;
    }
    let mut hashes = 0;
    if raw {
        while chars.get(open + hashes) == Some(&'#') {
            hashes += 1;
        }
    }
    open += hashes;
    if chars.get(open) != Some(&'"') {
        return None;
    }
    let mut close = open + 1;
    while close < chars.len() {
        if !raw && chars[close] == '\\' {
            close += 2;
            continue;
        }
        if chars[close] == '"' {
            let tail = &chars[close + 1..];
            if tail.len() >= hashes && tail[..hashes].iter().all(|c| *c == '#') {
                return Some(close + 1 + hashes);
            }
        }
        close += 1;
    }
    Some(chars.len())
}

/// Whether `code` names `name` as a path, not as part of a longer name.
fn mentions(code: &str, name: &str) -> bool {
    let mut from = 0;
    while let Some(at) = code[from..].find(name) {
        let start = from + at;
        let end = start + name.len();
        let bounded = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if bounded(code[..start].chars().next_back()) && bounded(code[end..].chars().next()) {
            return true;
        }
        from = end;
    }
    false
}

/// Whether `code` names `std::io` for something that opens a file, a socket or
/// a stream, rather than for one of the types in [`IO_TYPES`]. `std::io::Error`
/// and `std::io::Result<…>` name a type and open nothing; `std::io::Read`, a
/// bare `std::io`, or any other item under it is a reach for IO.
fn reaches_for_std_io(code: &str) -> bool {
    let mut from = 0;
    while let Some(at) = code[from..].find("std::io") {
        let start = from + at;
        let end = start + "std::io".len();
        let before = code[..start].chars().next_back();
        let bounded = !before.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let item = code[end..]
            .strip_prefix("::")
            .map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect::<String>()
            })
            .filter(|item| !item.is_empty());
        if bounded && item.as_deref().is_some_and(|item| IO_TYPES.contains(&item)) {
            from = end;
        } else if bounded {
            return true;
        } else {
            from = end;
        }
    }
    false
}

/// Each place in `text`, the source of the file at `shown`, that reaches for
/// IO, as `FILE:LINE: FORM`.
fn reaching_in(shown: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, line) in code_of(text).iter().enumerate() {
        for (source_name, _) in IO_CRATES {
            if mentions(line, source_name) {
                found.push(format!("{shown}:{}: the crate `{source_name}`", at + 1));
            }
        }
        for module in IO_MODULES {
            if mentions(line, module) {
                found.push(format!("{shown}:{}: the module `{module}`", at + 1));
            }
        }
        if reaches_for_std_io(line) {
            found.push(format!("{shown}:{}: the module `std::io`", at + 1));
        }
    }
    found
}

/// Every place in the domain that reaches for IO: its manifest's
/// dependencies, and its source's imports.
fn reaches_for_io() -> Vec<String> {
    let root = root();
    let manifest = root.join(MANIFEST);
    let mut found = reaching_in_manifest(
        &shown(&root, &manifest),
        &std::fs::read_to_string(&manifest).unwrap_or_default(),
    );
    for file in rust_files(&root.join(READ)) {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        found.extend(reaching_in(&shown(&root, &file), &text));
    }
    found
}

/// Decision 0009: the domain has no IO.
#[test]
fn the_domain_reaches_for_no_io() {
    let found = reaches_for_io();

    assert!(
        found.is_empty(),
        "{} places in the domain reach for IO:\n{}",
        found.len(),
        found.join("\n")
    );
}

/// The check reads the domain: it finds the crate's source files and its
/// manifest's dependencies, so a check that read nothing would not pass for
/// one that found nothing.
#[test]
fn the_check_reads_the_domain() {
    let root = root();
    let files = rust_files(&root.join(READ));

    assert!(
        files.iter().any(|file| file.ends_with("src/lib.rs")),
        "the check reads the domain's source, and found none"
    );

    let manifest =
        std::fs::read_to_string(root.join(MANIFEST)).expect("the domain's manifest is there");
    assert!(
        dependencies(&manifest)
            .iter()
            .any(|(_, name)| name == "serde"),
        "the check reads the domain's dependencies, and found none"
    );
}

/// A manifest with a dependency the domain may not have is caught; the same
/// crate under `[dev-dependencies]` is not, since a test may use the store's
/// fakes.
const MANIFESTS: &[(&str, Option<&str>)] = &[
    (
        "[dependencies]\nthread-flow-ports.workspace = true\n",
        Some("Cargo.toml:2: the dependency `thread-flow-ports`"),
    ),
    (
        "[dependencies]\nrusqlite = { version = \"0.40\" }\n",
        Some("Cargo.toml:2: the dependency `rusqlite`"),
    ),
    (
        "[dependencies]\nserde.workspace = true\nserde_json.workspace = true\n",
        None,
    ),
    (
        "[dev-dependencies]\nthread-flow-ports.workspace = true\n",
        None,
    ),
    (
        "[dependencies]\nserde.workspace = true\n\n[dev-dependencies]\nthread-flow-persistence.workspace = true\n",
        None,
    ),
];

/// Rule R4: a dependency the domain may not have is caught, and a
/// dev-dependency is not.
#[test]
fn an_io_dependency_is_caught_but_a_dev_dependency_is_not() {
    let mut wrong = Vec::new();
    for (text, said) in MANIFESTS {
        let found = reaching_in_manifest("Cargo.toml", text).into_iter().next();
        if found.as_deref() != *said {
            wrong.push((*said, found));
        }
    }

    assert_eq!(wrong, Vec::<(Option<&str>, Option<String>)>::new());
}

/// The reaches the check must catch, each planted in a text of its own, and
/// what it says of each: the line it starts on, and the form.
const PLANTED: &[(&str, &str)] = &[
    (
        "use thread_flow_ports::Store;\n",
        "x.rs:1: the crate `thread_flow_ports`",
    ),
    (
        "use thread_flow_persistence::MemoryStore;\n",
        "x.rs:1: the crate `thread_flow_persistence`",
    ),
    (
        "fn f() { let s = thread_flow_ports::Store::new(); }\n",
        "x.rs:1: the crate `thread_flow_ports`",
    ),
    ("use std::fs::File;\n", "x.rs:1: the module `std::fs`"),
    (
        "use std::net::TcpStream;\n",
        "x.rs:1: the module `std::net`",
    ),
    (
        "fn f() { std::process::Command::new(\"x\"); }\n",
        "x.rs:1: the module `std::process`",
    ),
    (
        "fn f() -> String { std::env::var(\"HOME\").unwrap() }\n",
        "x.rs:1: the module `std::env`",
    ),
    (
        "fn f() {\n    let p = std::fs::read(\"a\");\n}\n",
        "x.rs:2: the module `std::fs`",
    ),
    ("use tokio::task;\n", "x.rs:1: the crate `tokio`"),
    (
        "use async_std::fs::File;\n",
        "x.rs:1: the crate `async_std`",
    ),
    ("use std::io::Read;\n", "x.rs:1: the module `std::io`"),
    (
        "fn f() { std::io::copy(&mut a, &mut b); }\n",
        "x.rs:1: the module `std::io`",
    ),
    ("use std::io;\n", "x.rs:1: the module `std::io`"),
];

/// Rule R4: each reach the check must catch, planted, is caught where it
/// starts, and told as that form.
#[test]
fn each_planted_reach_is_caught() {
    let mut missed = Vec::new();
    for (text, said) in PLANTED {
        let found = reaching_in("x.rs", text);
        if found.first().map(String::as_str) != Some(*said) {
            missed.push((*said, found));
        }
    }

    assert_eq!(missed, Vec::<(&str, Vec<String>)>::new());
}

/// What only looks like IO is not caught: a name in a comment or a doc
/// comment, in a string, the standard library's error type, a value type of
/// the clock, a module that opens nothing, and a longer name.
const NOT_PLANTED: &[&str] = &[
    "// use std::fs::File;\nfn f() {}\n",
    "/* std::net::TcpStream, /* nested */ std::env */\nfn f() {}\n",
    "/// Reads a file with `std::fs`.\nfn f() {}\n",
    "fn f() -> &'static str { \"std::fs::read\" }\n",
    "fn f() -> std::io::Error { std::io::Error::new(std::io::ErrorKind::Other, \"x\") }\n",
    "use std::time::{Duration, SystemTime};\n",
    "use std::fmt;\nuse std::collections::BTreeMap;\n",
    "fn f() { let my_std::fs = 1; }\n",
    "fn f() -> std::io::Result<()> { Ok(()) }\n",
    "use std::io::Error;\nfn f() { let _ = std::io::ErrorKind::Other; }\n",
    "fn f() { let tokio_runtime = 1; let async_stdish = 2; }\n",
];

/// Rule R4: what only looks like a reach for IO is not caught, so the check
/// finds what is there and nothing else.
#[test]
fn what_only_looks_like_io_is_not_caught() {
    let caught: Vec<String> = NOT_PLANTED
        .iter()
        .flat_map(|text| reaching_in("x.rs", text))
        .collect();

    assert_eq!(caught, Vec::<String>::new());
}
