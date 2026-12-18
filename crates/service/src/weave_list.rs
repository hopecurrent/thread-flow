// SPDX-License-Identifier: LicenseRef-Proprietary
//! The weaves Thread Flow knows, as a character reads them with the tool
//! `weaves` (`specs/11-weaves.md`, `WEAVE-list-tool`).
//!
//! A line is made from the weave's row in the Settings view, so a character
//! and the person read one state from one home. What the row holds and a
//! model is not told is left out: the token's variable, and any path on the
//! device (`C-ai-unlinkable`).

use thread_flow_protocol::WeaveRow;

/// What the tool answers when Thread Flow knows no weave.
pub const NONE: &str = "Thread Flow knows no weave yet.";

/// What stands in a fault's words for a path on the device.
const A_PATH: &str = "a path on this device";

/// One line for each row, or [`NONE`]. `from_folder` gives the path from the
/// working folder of a file inside it, and none for any other file.
#[must_use]
pub fn lines(rows: &[WeaveRow], from_folder: impl Fn(&str) -> Option<String>) -> Vec<String> {
    if rows.is_empty() {
        return vec![String::from(NONE)];
    }
    rows.iter()
        .map(|row| {
            let head = format!("{}: {}; at {}", row.id, row.name, row.address);
            let Some(runs) = &row.runs else {
                return format!("{head}; not run by Thread Flow");
            };
            let file = from_folder(&runs.file).unwrap_or_else(|| file_name(&runs.file));
            let state = row.fault.as_ref().map_or_else(
                || String::from("started"),
                |fault| {
                    format!(
                        "faulted: {}",
                        without_paths(&fault.replace(&runs.file, &file))
                    )
                },
            );
            format!("{head}; run by Thread Flow from {file}; {state}")
        })
        .collect()
}

/// The last part of a path on this device.
fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// `text` on one line, with no absolute path in it.
fn without_paths(text: &str) -> String {
    text.lines()
        .map(|line| without_path(line.trim()))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

/// One line with no absolute path in it. A folder's name may hold a space or
/// a comma, so where a path ends cannot be told: everything from the first
/// path to the `:` or `;` after the line's last separator goes, which may
/// lose some words and never keeps a part of a path.
fn without_path(line: &str) -> String {
    let Some(start) = line
        .char_indices()
        .map(|(at, _)| at)
        .find(|at| starts_a_path(line, *at))
    else {
        return line.to_owned();
    };
    let (before, path) = line.split_at(start);
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let after = name.find([':', ';']).map_or("", |end| name.split_at(end).1);
    format!("{before}{A_PATH}{after}")
}

/// Whether an absolute path starts at `at`: from the root, from the home
/// folder, from a drive, from a share, or as a `file` URL. The slashes of any
/// other URL and of a path from a folder start none.
fn starts_a_path(line: &str, at: usize) -> bool {
    let (before, rest) = line.split_at(at);
    if before
        .chars()
        .next_back()
        .is_some_and(|one| one.is_alphanumeric() || "._-/\\".contains(one))
    {
        return false;
    }
    let mut next = rest.chars();
    match (next.next(), next.next(), next.next()) {
        (Some('/'), Some('/'), _) => !before.ends_with(':'),
        (Some('/'), Some(one), _) => !one.is_whitespace(),
        (Some('~'), Some('/' | '\\'), _) | (Some('\\'), Some('\\'), _) => true,
        (Some(drive), Some(':'), Some('/' | '\\')) => drive.is_ascii_alphabetic(),
        _ => rest.starts_with("file://"),
    }
}
