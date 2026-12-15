// SPDX-License-Identifier: LicenseRef-Proprietary
//! The paths a person's answer could mean (`WALK-candidates`). Code lists
//! them, within fixed bounds, and the model picks one; so a model never
//! makes a path up. Only names are read: no file is opened.

use crate::form::{Form, expanded};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The home folder's well-known places, each with the word in an answer
/// that names it.
pub const PLACES: [(&str, &str); 3] = [
    ("desktop", "Desktop"),
    ("document", "Documents"),
    ("download", "Downloads"),
];

/// How far the search goes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    /// How many folders deep: 1 is a place's own entries.
    pub depth: usize,
    /// The most candidates listed.
    pub candidates: usize,
    /// The most bytes one candidate's path may hold; a longer one is left
    /// out.
    pub path_bytes: usize,
    /// The longest the search may take, in milliseconds.
    pub millis: u64,
}

/// Where the search may look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    /// The person's home folder, when the environment names one.
    pub home: Option<PathBuf>,
    /// The folders Thread Flow was told of, each an absolute path.
    pub folders: Vec<PathBuf>,
}

/// What a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The candidates, each a full path, nearest a place's top first.
    pub paths: Vec<String>,
    /// Whether the search stopped at a bound with more left to see.
    pub more: bool,
}

/// The folders `answer` could mean: the folders Thread Flow was told of, the
/// home's well-known places the answer names, and the answer itself when it
/// is a folder's path.
fn places(answer: &str, named: &str, places: &Places) -> Vec<PathBuf> {
    let lower = answer.to_lowercase();
    let mut folders = places.folders.clone();
    if let Some(home) = &places.home {
        folders.extend(
            PLACES
                .iter()
                .filter(|(word, _)| lower.contains(word))
                .map(|(_, place)| home.join(place)),
        );
    }
    if named.starts_with('/') {
        folders.push(PathBuf::from(named));
    }
    folders
}

/// A folder's entries that are not hidden, by name: each one's path, and
/// whether it is a folder; a link is neither a file nor a folder.
fn entries(folder: &Path) -> Vec<(PathBuf, bool)> {
    let mut entries: Vec<(PathBuf, bool)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            (kind.is_dir() || kind.is_file()).then(|| (entry.path(), kind.is_dir()))
        })
        .collect();
    entries.sort();
    entries
}

/// The candidates for a fact of `form` that `answer` could mean. An answer
/// that is itself a path of the form is the one candidate. Otherwise the
/// places the answer could mean are read, nearest entries first, within
/// `bounds`: hidden entries are passed over and links are not followed.
#[must_use]
pub fn candidates(form: &Form, answer: &str, places_known: &Places, bounds: &Bounds) -> Found {
    let home = places_known.home.as_deref();
    let named = expanded(answer.trim(), home);
    if let Ok(Value::String(path)) = form.take(&Value::from(named.as_str()), home) {
        return Found {
            paths: vec![path],
            more: false,
        };
    }
    let wants_folder = matches!(form, Form::Folder);
    let suffix = match form {
        Form::File { suffix } => suffix.as_str(),
        _ => "",
    };
    let started = Instant::now();
    let within = Duration::from_millis(bounds.millis);
    let mut found = Found::default();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut waiting: VecDeque<(PathBuf, bool, usize)> = places(answer, &named, places_known)
        .into_iter()
        .filter(|place| place.is_dir())
        .map(|place| (place, true, 0))
        .collect();
    while let Some((path, is_folder, depth)) = waiting.pop_front() {
        if !seen.insert(path.clone()) {
            continue;
        }
        if started.elapsed() >= within {
            found.more = true;
            break;
        }
        let text = path.to_string_lossy().into_owned();
        if is_folder == wants_folder && text.ends_with(suffix) && text.len() <= bounds.path_bytes {
            if found.paths.len() == bounds.candidates {
                found.more = true;
                break;
            }
            found.paths.push(text);
        }
        if is_folder && depth < bounds.depth {
            waiting.extend(
                entries(&path)
                    .into_iter()
                    .map(|(entry, is_folder)| (entry, is_folder, depth + 1)),
            );
        }
    }
    found
}
