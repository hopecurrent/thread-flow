// SPDX-License-Identifier: LicenseRef-Proprietary
//! The source port's adapter: the working folder the person chose, worked in
//! place. thread-flow makes no copy, no branch and no worktree for a card,
//! and a card need not change files at all. A person who wants a card's work
//! kept apart makes that place, a worktree or a clone, and points thread-flow
//! at it; history and review are the person's own tools' (the owner, Nov 24).

use crate::places::Recorder;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_ports::Source;

/// The folders a walk never enters, as pi's own `find` leaves them out.
pub const NEVER_WALKED: [&str; 2] = [".git", "node_modules"];

/// Every file under `folder` that the tree walks, relative to it, in order:
/// what git tracks or would track in a git work tree, and every file but
/// [`NEVER_WALKED`] elsewhere. The knowledge index uses the same rule, so a
/// folder has one answer for what its text is.
///
/// # Errors
///
/// When the folder or the device refuses.
pub fn tracked_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    if let Some(found) = git_files(folder, Path::new("")) {
        return Ok(found);
    }
    walk(folder)
}

/// Every file under `folder`, relative to it, in order.
fn files_under(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut todo = vec![folder.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next)? {
            let path = entry?.path();
            if path.is_dir() {
                todo.push(path);
            } else if let Ok(rel) = path.strip_prefix(folder) {
                found.push(rel.to_path_buf());
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Every file under `folder`, relative to it, leaving out [`NEVER_WALKED`].
fn walk(folder: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(files_under(folder)?
        .into_iter()
        .filter(|file| {
            !file
                .components()
                .any(|part| NEVER_WALKED.iter().any(|never| part.as_os_str() == *never))
        })
        .collect())
}

fn not_a_folder(rel: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!("no folder {}", rel.display()),
    )
}

/// The files git tracks or would track under `rel` in `root`, relative to
/// `root`; none when `root` is in no git work tree.
fn git_files(root: &Path, rel: &Path) -> Option<Vec<PathBuf>> {
    let under = rel.display().to_string();
    let under = if under.is_empty() {
        String::from(".")
    } else {
        under
    };
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            &under,
        ])
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    let mut found: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .filter(|path| root.join(path).is_file())
        .collect();
    found.sort();
    found.dedup();
    Some(found)
}

/// The working folder, worked in place: a card reads and writes the
/// folder's own files, and every card sees every other card's writes.
/// Opening, landing and discarding keep the port's defaults: nothing.
#[derive(Clone, Debug)]
pub struct FolderSource {
    root: PathBuf,
    places: Recorder,
    /// The card's place, when a run opened one; the working folder otherwise.
    roots: Arc<Mutex<BTreeMap<u64, PathBuf>>>,
}

impl FolderSource {
    /// The source over `root`, the working folder.
    #[must_use]
    pub fn new(root: PathBuf) -> FolderSource {
        FolderSource {
            root,
            places: Recorder::new(),
            roots: Arc::default(),
        }
    }

    /// The places this source handed out, by card, for a reader that wants
    /// them; a clone of the handle shares them (the owner, Nov 25).
    #[must_use]
    pub fn recorder(&self) -> Recorder {
        self.places.clone()
    }

    fn root_of(&self, card: u64) -> PathBuf {
        self.roots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&card)
            .cloned()
            .unwrap_or_else(|| self.root.clone())
    }
}

impl Source for FolderSource {
    fn start_in(&mut self, card: u64, root: &Path) -> io::Result<()> {
        self.roots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(card, root.to_path_buf());
        Ok(())
    }

    /// Nothing to make: the card works in the folder as it is.
    fn open(&mut self, _card: u64) -> io::Result<()> {
        if self.root.is_dir() {
            Ok(())
        } else {
            Err(not_a_folder(&self.root))
        }
    }

    fn read_place(&self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        self.places.read(card, rel);
        Ok(self.root_of(card).join(rel))
    }

    fn write_place(&mut self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        self.places.wrote(card, rel);
        Ok(self.root_of(card).join(rel))
    }

    /// The card's work goes, so the places it used describe nothing worth
    /// keeping, and they go with it.
    fn discard(&mut self, card: u64) -> io::Result<()> {
        self.places.forget(card);
        self.roots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&card);
        Ok(())
    }

    fn list(&self, card: u64, rel: &Path) -> io::Result<Vec<String>> {
        let folder = self.root_of(card).join(rel);
        if !folder.is_dir() {
            return Err(not_a_folder(rel));
        }
        let mut names = Vec::new();
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            names.push(if entry.path().is_dir() {
                format!("{name}/")
            } else {
                name
            });
        }
        names.sort();
        Ok(names)
    }

    /// In a git work tree, the files git tracks or would track, so what git
    /// ignores stays out; elsewhere, every file but [`NEVER_WALKED`].
    fn files(&self, card: u64, rel: &Path) -> io::Result<Vec<PathBuf>> {
        let root = self.root_of(card);
        let folder = root.join(rel);
        if !folder.is_dir() {
            return Err(not_a_folder(rel));
        }
        if let Some(found) = git_files(&root, rel) {
            return Ok(found);
        }
        Ok(walk(&folder)?
            .into_iter()
            .map(|file| rel.join(file))
            .collect())
    }

    fn workdir(&self, card: u64) -> Option<PathBuf> {
        Some(self.root_of(card))
    }
}
