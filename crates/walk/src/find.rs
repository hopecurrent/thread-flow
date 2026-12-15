// SPDX-License-Identifier: LicenseRef-Proprietary
//! The places code can look, and the paths it finds there
//! (`WALK-places`, `WALK-candidates`). The model says which place a person's
//! words mean; code lists what is there, within fixed bounds, and the model
//! picks one, so a model never makes a path up. Only names are read: no
//! file is opened.

use crate::form::{Form, NAME_MOST, PATH_MOST, bounded, expanded, shown};
use serde::Deserialize;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The home folder's well-known places: the name the model gives one by, the
/// folder's own name, and how a sentence to the person says it.
const WELL_KNOWN: [(&str, &str, &str); 3] = [
    ("desktop", "Desktop", "on your desktop"),
    ("documents", "Documents", "in your documents"),
    ("downloads", "Downloads", "in your downloads"),
];
/// The name of every place at once, for a person who does not say where.
pub const ANYWHERE: &str = "anywhere";
/// The most folders Thread Flow works in that are offered by name.
pub const FOLDERS_MOST: usize = 20;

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

/// One place code can look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The name the model gives it by, or its path when the person named a
    /// folder.
    pub name: String,
    /// How a sentence to the person says it, as in "on your desktop".
    pub label: String,
    /// The folders it stands for.
    pub roots: Vec<PathBuf>,
}

impl Places {
    /// The places the model may name: the home's well-known ones, each
    /// folder Thread Flow works in by its own name, and every one at once.
    /// A folder whose name is taken, or no name to offer, is looked in only
    /// with every other one.
    #[must_use]
    pub fn offered(&self) -> Vec<Place> {
        let mut offered: Vec<Place> = self
            .home
            .iter()
            .flat_map(|home| {
                WELL_KNOWN.map(|(name, folder, label)| Place {
                    name: name.to_owned(),
                    label: label.to_owned(),
                    roots: vec![home.join(folder)],
                })
            })
            .collect();
        for folder in self.folders.iter().take(FOLDERS_MOST) {
            let name = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let taken = |name: &str| {
                name.eq_ignore_ascii_case(ANYWHERE)
                    || offered
                        .iter()
                        .any(|place| place.name.eq_ignore_ascii_case(name))
            };
            if bounded(&name, NAME_MOST) && !taken(&name) {
                offered.push(Place {
                    label: format!("in the folder {name}"),
                    name,
                    roots: vec![folder.clone()],
                });
            }
        }
        let mut roots = self.folders.clone();
        roots.extend(
            self.home
                .iter()
                .flat_map(|home| WELL_KNOWN.map(|(_, folder, _)| home.join(folder))),
        );
        if !roots.is_empty() {
            offered.push(Place {
                name: ANYWHERE.to_owned(),
                label: String::from("in the places I can look"),
                roots,
            });
        }
        offered
    }

    /// The place `named` names: one that is offered, or a folder on this
    /// device by its path.
    #[must_use]
    pub fn named(&self, named: &str) -> Option<Place> {
        let named = named.trim();
        let offered = self
            .offered()
            .into_iter()
            .find(|place| place.name.eq_ignore_ascii_case(named));
        offered.or_else(|| {
            let home = self.home.as_deref();
            let path = expanded(named, home);
            let there =
                bounded(&path, PATH_MOST) && path.starts_with('/') && Path::new(&path).is_dir();
            there.then(|| Place {
                label: format!("in {}", shown(&path, home)),
                roots: vec![PathBuf::from(&path)],
                name: path,
            })
        })
    }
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

/// The candidates for a fact of `form` at `place`, nearest entries first,
/// within `bounds`: hidden entries are passed over and links are not
/// followed.
#[must_use]
pub fn candidates(form: &Form, place: &Place, bounds: &Bounds) -> Found {
    let wants_folder = matches!(form, Form::Folder);
    let suffix = match form {
        Form::File { suffix } => suffix.as_str(),
        _ => "",
    };
    let started = Instant::now();
    let within = Duration::from_millis(bounds.millis);
    let mut found = Found::default();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut waiting: VecDeque<(PathBuf, bool, usize)> = place
        .roots
        .iter()
        .filter(|root| root.is_dir())
        .map(|root| (root.clone(), true, 0))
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
