// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What differs by system is one part (decision 0025, points 1 and 6;
//! `design/seams/system.md`, invariant 1;
//! `design/notes/2026-12-17-every-system.md`, rule 5): this test reads the
//! workspace's Rust source, its tests among it, and fails on each place
//! outside the part that names a system, with the file, the line and the
//! form.
//!
//! The source is read as Rust's tokens, never as lines: a comment, a doc
//! comment among them, is no code and is passed over; a string is one token,
//! so a name inside it is no code either, but a string that runs a program
//! from a system's own folder is; and a form split over lines is one form.
//! The forms are in [`form_of`]. The places allowed to name a system are
//! [`ALLOWED`], each with its reason, and the one form in one file more is
//! [`ALLOWED_FORMS`] (decision 0027); nothing else is let through.
//!
//! The companion tests plant each form in a text of their own and show it is
//! caught, and plant what only looks like one and show it is not.

use std::path::{Path, PathBuf};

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
        "a link, a folder this account may not write in or that it shares, and a name that is no \
         text, made as each system makes them for a test, beside the program a test runs",
    ),
];

/// The one form, in one file outside the places above, that may name a
/// system, and why: the file, the form as the check tells it, and the
/// reason. Any other form in that file is caught (decision 0027, point 3).
const ALLOWED_FORMS: &[(&str, &str, &str)] = &[(
    "app/src-tauri/src/main.rs",
    "the attribute `windows_subsystem`",
    "Rust takes it only at the root of the shell's binary crate, so it cannot move into the part \
     (decision 0027, point 3)",
)];

/// Whether `found`, as [`named_in`] tells a place (`FILE:LINE: FORM`), is
/// a form [`ALLOWED_FORMS`] lets through in its file.
fn allowed_form(found: &str) -> bool {
    ALLOWED_FORMS.iter().any(|(file, form, _)| {
        found
            .strip_prefix(file)
            .and_then(|rest| rest.strip_prefix(':'))
            .and_then(|rest| rest.split_once(": "))
            .is_some_and(|(line, said)| line.parse::<usize>().is_ok() && said == *form)
    })
}

/// The folders, under the root, whose Rust source is read.
const READ: &[&str] = &["crates", "app/src-tauri", "tests"];

/// A system's own name, as `cfg` and a module of one system name it.
const SYSTEMS: &[&str] = &["unix", "windows"];

/// What a configuration names a system by, besides [`SYSTEMS`].
const CONFIGURED_BY: &[&str] = &["target_os", "target_family", "target_vendor", "target_env"];

/// The crates that are a system's own, or that hold what differs by system:
/// named outside the part, they bring a system in.
const SYSTEM_CRATES: &[&str] = &["nix", "libc", "windows_sys", "winapi", "process_wrap"];

/// The standard library's names of the system the program runs on.
const SYSTEM_CONSTS: &[&str] = &["OS", "FAMILY"];

/// A signal's or a console event's name, as code uses one.
const SIGNALS: &[&str] = &[
    "SIGTERM",
    "SIGKILL",
    "SIGINT",
    "SIGHUP",
    "SIGQUIT",
    "SIGUSR1",
    "SIGUSR2",
    "SIGCHLD",
    "SIGPIPE",
    "SIGSTOP",
    "SIGCONT",
    "SIGALRM",
    "SIGABRT",
    "SignalKind",
    "CTRL_C_EVENT",
    "CTRL_BREAK_EVENT",
];

/// A system's own folders of programs, as a string that runs one names them.
const SYSTEM_FOLDERS: &[&str] = &["/bin/", "/usr/bin/", "/sbin/", "/usr/sbin/"];

/// The attribute of one system alone that a crate's root can hold.
const SYSTEM_ATTRIBUTES: &[&str] = &["windows_subsystem"];

/// One of Rust's tokens, as far as this test tells them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    /// A name: a keyword, an identifier, a lifetime's name.
    Name(String),
    /// A string's text, without its quotes, its escapes as written.
    Text(String),
    /// `::`.
    Path,
    /// Any other sign, one character.
    Sign(char),
}

/// The tokens of `source`, each with its line, comments left out.
fn tokens(source: &str) -> Vec<(usize, Token)> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    let mut line = 1;
    let next = |at: usize| chars.get(at).copied().unwrap_or('\0');
    while at < chars.len() {
        let here = chars[at];
        if here == '\n' {
            line += 1;
            at += 1;
        } else if here.is_whitespace() {
            at += 1;
        } else if here == '/' && next(at + 1) == '/' {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
        } else if here == '/' && next(at + 1) == '*' {
            let mut depth = 0;
            loop {
                if at >= chars.len() {
                    break;
                }
                if chars[at] == '/' && next(at + 1) == '*' {
                    depth += 1;
                    at += 2;
                } else if chars[at] == '*' && next(at + 1) == '/' {
                    depth -= 1;
                    at += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if chars[at] == '\n' {
                        line += 1;
                    }
                    at += 1;
                }
            }
        } else if let Some((text, after, lines)) = string_at(&chars, at) {
            found.push((line, Token::Text(text)));
            line += lines;
            at = after;
        } else if here == '\'' {
            // A character, or a lifetime's or a label's name.
            if next(at + 1) == '\\' {
                at += 2;
                while at < chars.len() && chars[at] != '\'' {
                    at += 1;
                }
                at += 1;
            } else if next(at + 2) == '\'' {
                at += 3;
            } else {
                at += 1;
            }
        } else if here.is_alphabetic() || here == '_' {
            let start = at;
            while at < chars.len() && (chars[at].is_alphanumeric() || chars[at] == '_') {
                at += 1;
            }
            let name: String = chars[start..at].iter().collect();
            let name = name.strip_prefix("r#").map_or(name.clone(), str::to_owned);
            found.push((line, Token::Name(name)));
        } else if here.is_ascii_digit() {
            while at < chars.len() && (chars[at].is_alphanumeric() || chars[at] == '_') {
                at += 1;
            }
        } else if here == ':' && next(at + 1) == ':' {
            found.push((line, Token::Path));
            at += 2;
        } else {
            found.push((line, Token::Sign(here)));
            at += 1;
        }
    }
    found
}

/// The string that starts at `at`, when one does: its text, the place after
/// it, and how many lines it spans. A string is plain (`"…"`), raw
/// (`r"…"`, `r#"…"#`), and may be of bytes or for C (`b`, `c`).
fn string_at(chars: &[char], at: usize) -> Option<(String, usize, usize)> {
    let mut start = at;
    if matches!(chars.get(start), Some('b' | 'c')) {
        start += 1;
    }
    let raw = chars.get(start) == Some(&'r');
    if raw {
        start += 1;
    }
    let mut hashes = 0;
    while raw && chars.get(start + hashes) == Some(&'#') {
        hashes += 1;
    }
    start += hashes;
    if chars.get(start) != Some(&'"') {
        return None;
    }
    let mut end = start + 1;
    loop {
        match chars.get(end) {
            None => break,
            Some('\\') if !raw => end += 2,
            Some('"') if (0..hashes).all(|more| chars.get(end + 1 + more) == Some(&'#')) => break,
            Some(_) => end += 1,
        }
    }
    let text: String = chars[start + 1..end.min(chars.len())].iter().collect();
    let lines = text.matches('\n').count();
    Some((text, end + 1 + hashes, lines))
}

/// Whether `token` is the name `name`.
fn is(token: Option<&(usize, Token)>, name: &str) -> bool {
    matches!(token, Some((_, Token::Name(found))) if found == name)
}

/// Whether `token` is a name among `names`.
fn among(token: Option<&(usize, Token)>, names: &[&str]) -> bool {
    matches!(token, Some((_, Token::Name(found))) if names.contains(&found.as_str()))
}

/// Whether `token` is `::`.
fn path_sign(token: Option<&(usize, Token)>) -> bool {
    matches!(token, Some((_, Token::Path)))
}

/// The tokens of the group in brackets that opens at `at`, `(` or `[`, up
/// to the one that closes it.
fn group(tokens: &[(usize, Token)], at: usize) -> &[(usize, Token)] {
    let mut depth = 0;
    for (end, (_, token)) in tokens.iter().enumerate().skip(at) {
        match token {
            Token::Sign('(' | '[' | '{') => depth += 1,
            Token::Sign(')' | ']' | '}') => {
                depth -= 1;
                if depth == 0 {
                    return &tokens[at..=end];
                }
            }
            _ => {}
        }
    }
    &tokens[at..]
}

/// The form of a system's name that starts at the token `at` of `tokens`,
/// when one does:
///
/// - a configuration that names a system: `cfg`, `cfg!` or `cfg_attr`, with
///   `unix`, `windows`, `target_os` or the like anywhere in its brackets,
///   however they are split over lines;
/// - a module of one system: `unix` or `windows` beside `::`, as in
///   `std::os::unix`, `use std::{os::windows::…}`, `tokio::signal::unix`;
///   and the standard library's `std::os`;
/// - a crate of one system, or that holds what differs by system, used by
///   its name: `nix`, `libc`, `windows_sys`, `winapi`, `process_wrap`;
/// - the standard library's name of the system: `consts::OS`,
///   `consts::FAMILY`;
/// - a signal's or a console event's name as code;
/// - a string that runs a program from a system's own folder, `"/bin/…"`;
/// - an attribute of one system alone, `windows_subsystem`.
fn form_of(tokens: &[(usize, Token)], at: usize) -> Option<String> {
    let here = tokens.get(at);
    let after = tokens.get(at + 1);
    let before = at.checked_sub(1).and_then(|back| tokens.get(back));
    let (_, token) = here?;
    if is(here, "cfg") || is(here, "cfg_attr") {
        let open = if matches!(after, Some((_, Token::Sign('!')))) {
            at + 2
        } else {
            at + 1
        };
        if matches!(tokens.get(open), Some((_, Token::Sign('(')))) {
            let named = group(tokens, open)
                .iter()
                .find_map(|(_, token)| match token {
                    Token::Name(name)
                        if SYSTEMS.contains(&name.as_str())
                            || CONFIGURED_BY.contains(&name.as_str()) =>
                    {
                        Some(name.clone())
                    }
                    _ => None,
                });
            return named.map(|name| format!("a configuration of `{name}`"));
        }
        return None;
    }
    if among(here, SYSTEMS) && (path_sign(after) || path_sign(before)) {
        return Some(format!("the module `{}`", name_of(token)));
    }
    if is(here, "std") && path_sign(after) && is(tokens.get(at + 2), "os") {
        return Some(String::from("the module `std::os`"));
    }
    if among(here, SYSTEM_CRATES) && !matches!(before, Some((_, Token::Sign('.')))) {
        return Some(format!("the crate `{}`", name_of(token)));
    }
    if is(here, "consts") && path_sign(after) && among(tokens.get(at + 2), SYSTEM_CONSTS) {
        return Some(String::from("the system's name, `std::env::consts`"));
    }
    if among(here, SIGNALS) {
        return Some(format!("the signal `{}`", name_of(token)));
    }
    if among(here, SYSTEM_ATTRIBUTES) {
        return Some(format!("the attribute `{}`", name_of(token)));
    }
    if let Token::Text(text) = token
        && SYSTEM_FOLDERS.iter().any(|folder| text.starts_with(folder))
    {
        return Some(format!("a program run from a system's folder, `{text}`"));
    }
    None
}

/// The name a token holds, or nothing.
fn name_of(token: &Token) -> &str {
    match token {
        Token::Name(name) | Token::Text(name) => name,
        _ => "",
    }
}

/// Each place in `text`, the source of the file at `shown`, that names a
/// system, as `FILE:LINE: FORM`, once for each form that starts there; a
/// `cfg` group is told once, not once more for each name in it.
fn named_in(shown: &str, text: &str) -> Vec<String> {
    let tokens = tokens(text);
    let mut found = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        match form_of(&tokens, at) {
            Some(form) => {
                found.push(format!("{shown}:{}: {form}", tokens[at].0));
                at += if is(tokens.get(at), "cfg") || is(tokens.get(at), "cfg_attr") {
                    group(&tokens, at + 1).len().max(1)
                } else {
                    1
                };
            }
            None => at += 1,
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

/// Every place outside the allowed places that names a system.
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
        .filter(|found| !allowed_form(found))
        .collect()
}

/// Decision 0025, point 6: no source outside the part names a system.
#[test]
fn no_source_outside_the_part_names_a_system() {
    let named = named_outside_the_part();

    assert!(
        named.is_empty(),
        "{} places outside crates/system name a system:\n{}",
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

/// Each file of an allowed form is there, and holds that form, so the list
/// holds no form that went.
#[test]
fn each_allowed_form_is_there() {
    let root = root();

    let gone: Vec<&str> = ALLOWED_FORMS
        .iter()
        .filter(|(file, form, _)| {
            let text = std::fs::read_to_string(root.join(file)).unwrap_or_default();
            !named_in(file, &text)
                .iter()
                .any(|found| found.ends_with(&format!(": {form}")))
        })
        .map(|(file, _, _)| *file)
        .collect();

    assert_eq!(gone, Vec::<&str>::new());
}

/// Places as the check tells them, and whether [`ALLOWED_FORMS`] lets each
/// through: the attribute in `main.rs`, and not elsewhere, not another form
/// in `main.rs`, and not a file whose name only starts as `main.rs`.
const FORMS_TOLD: &[(&str, bool)] = &[
    (
        "app/src-tauri/src/main.rs:5: the attribute `windows_subsystem`",
        true,
    ),
    (
        "app/src-tauri/src/lib.rs:5: the attribute `windows_subsystem`",
        false,
    ),
    (
        "app/src-tauri/src/main.rs:5: a configuration of `windows`",
        false,
    ),
    (
        "app/src-tauri/src/main.rs.bak:5: the attribute `windows_subsystem`",
        false,
    ),
];

/// Decision 0027, point 3: the allowed form passes in its own file alone,
/// and another form in that file is still caught.
#[test]
fn only_the_allowed_form_passes_in_its_file() {
    let wrong: Vec<&(&str, bool)> = FORMS_TOLD
        .iter()
        .filter(|(found, allowed)| allowed_form(found) != *allowed)
        .collect();

    assert_eq!(wrong, Vec::<&(&str, bool)>::new());
}

/// The forms the check must catch, each planted in a text of its own, and
/// what it says of each: the line it starts on, and the form.
const PLANTED: &[(&str, &str)] = &[
    (
        "#[cfg(unix)]\nfn f() {}\n",
        "x.rs:1: a configuration of `unix`",
    ),
    (
        "#[cfg(windows)]\nfn f() {}\n",
        "x.rs:1: a configuration of `windows`",
    ),
    (
        "#[cfg_attr(unix, allow(dead_code))]\nfn f() {}\n",
        "x.rs:1: a configuration of `unix`",
    ),
    (
        "#[cfg(any(\n    target_os = \"macos\",\n    target_os = \"linux\"\n))]\nfn f() {}\n",
        "x.rs:1: a configuration of `target_os`",
    ),
    (
        "#[cfg(\n    all(\n        not(\n            windows\n        )\n    )\n)]\nfn f() {}\n",
        "x.rs:1: a configuration of `windows`",
    ),
    (
        "fn f() -> bool { cfg!(target_family = \"unix\") }\n",
        "x.rs:1: a configuration of `target_family`",
    ),
    (
        "use std::{io, os::unix::fs::PermissionsExt};\n",
        "x.rs:1: the module `unix`",
    ),
    (
        "use std::{\n    io,\n    os::windows::process::CommandExt,\n};\n",
        "x.rs:3: the module `windows`",
    ),
    (
        "fn f() { let s = std::os::unix::net::UnixStream::pair(); }\n",
        "x.rs:1: the module `std::os`",
    ),
    (
        "async fn f() { let s = tokio::signal::unix::signal(k); }\n",
        "x.rs:1: the module `unix`",
    ),
    (
        "use tokio::signal::{\n    windows::ctrl_break,\n};\n",
        "x.rs:2: the module `windows`",
    ),
    ("use nix::sys::signal;\n", "x.rs:1: the crate `nix`"),
    (
        "fn f() { unsafe { libc::getpid() }; }\n",
        "x.rs:1: the crate `libc`",
    ),
    (
        "use windows_sys::Win32::Foundation::HANDLE;\n",
        "x.rs:1: the crate `windows_sys`",
    ),
    ("extern crate winapi;\n", "x.rs:1: the crate `winapi`"),
    (
        "use process_wrap::std::CommandWrap;\n",
        "x.rs:1: the crate `process_wrap`",
    ),
    (
        "fn f() -> &'static str { std::env::consts::OS }\n",
        "x.rs:1: the system's name, `std::env::consts`",
    ),
    (
        "use std::env::consts::FAMILY;\n",
        "x.rs:1: the system's name, `std::env::consts`",
    ),
    (
        "fn f() { kill(pid, Signal::SIGTERM); }\n",
        "x.rs:1: the signal `SIGTERM`",
    ),
    (
        "fn f() { signal(SignalKind::hangup()); }\n",
        "x.rs:1: the signal `SignalKind`",
    ),
    (
        "fn f() { Command::new(\"/bin/sh\"); }\n",
        "x.rs:1: a program run from a system's folder, `/bin/sh`",
    ),
    (
        "fn f() { Command::new(r#\"/usr/bin/env\"#); }\n",
        "x.rs:1: a program run from a system's folder, `/usr/bin/env`",
    ),
    (
        "#![cfg_attr(not(debug_assertions), windows_subsystem = \"windows\")]\n",
        "x.rs:1: the attribute `windows_subsystem`",
    ),
];

/// Rule 5: each form the check must catch, planted, is caught where it
/// starts, and told as that form.
#[test]
fn each_planted_form_is_caught() {
    let missed: Vec<(&str, Vec<String>)> = PLANTED
        .iter()
        .map(|(text, said)| (*said, named_in("x.rs", text)))
        .filter(|(said, found)| found.first().map(String::as_str) != Some(*said))
        .collect();

    assert_eq!(missed, Vec::<(&str, Vec<String>)>::new());
}

/// What only looks like a system's name is not caught: a name in a comment
/// or a doc comment, in a string, a system's name as a word of a longer
/// name, a field or a method of that name, a configuration of no system.
const NOT_PLANTED: &[&str] = &[
    "// #[cfg(unix)] in a comment\nfn f() {}\n",
    "/* use std::os::unix; /* nested */ cfg(windows) */\nfn f() {}\n",
    "/// Sends `SIGTERM` on Unix, `std::os::unix`.\nfn f() {}\n",
    "fn f() -> &'static str { \"cfg(unix) and std::os::windows and SIGTERM\" }\n",
    "fn f() -> &'static str { r#\"#[cfg(windows)]\"# }\n",
    "fn f() { let unix_time = 1; let windows_count = 2; }\n",
    "fn f(s: S) { s.unix; s.nix(); }\n",
    "#[cfg(test)]\nmod tests {}\n",
    "#[cfg(feature = \"unix\")]\nfn f() {}\n",
    "fn f() -> char { let c = '\"'; c }\nfn g<'a>(x: &'a str) -> &'a str { x }\n",
    "fn f() { Command::new(\"sh\").arg(\"/tmp/bin/x\"); }\n",
    "fn f() -> &'static str { std::env::consts::EXE_SUFFIX }\n",
];

/// Rule 5: what only looks like a system's name is not caught, so the check
/// finds what is there and nothing else.
#[test]
fn what_only_looks_like_a_system_is_not_caught() {
    let caught: Vec<String> = NOT_PLANTED
        .iter()
        .flat_map(|text| named_in("x.rs", text))
        .collect();

    assert_eq!(caught, Vec::<String>::new());
}
