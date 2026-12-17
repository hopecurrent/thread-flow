// SPDX-License-Identifier: LicenseRef-Proprietary
//! The folder seam's git adapter: one folder's own repository, and a real
//! worktree under a configured root for each card that works on it
//! (`specs/06-resources.md`, `FOLD-*`; `design/seams/folder.md`).
//!
//! The adapter is in the server, behind [`thread_flow_ports::Folder`]. The
//! service depends on the port and never on git. A place is made with
//! `git worktree add`, committed and pushed from the place, and merged into
//! the folder itself. Nothing here writes a folder's own checkout except a
//! merge, and a merge is the caller's accept.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use thread_flow_ports::folder::{
    Committed, Cursor, Folder, Head, Location, Merge, OutsideEvent, OutsideKind, Place, Sha,
};
use thread_flow_service::resources::Registry;
use thread_flow_system::real_path;

/// One registered folder, as the adapter reaches it.
#[derive(Clone, Debug, Default)]
struct Configured {
    location: PathBuf,
    remote: Option<String>,
    branch: String,
    /// The root this folder's card places use. A place is `root/<card>`.
    place_root: Option<PathBuf>,
    /// Whether a folder resource's body made this setting. Such a setting
    /// stands only while the registry the adapter follows holds the folder.
    resource: bool,
}

/// One git folder and the places it hands out.
#[derive(Clone, Debug)]
pub struct GitFolders {
    places: PathBuf,
    /// The person's folders as Settings keeps them now, when the adapter
    /// follows them (`FOLD-calls`).
    registry: Option<Arc<Mutex<Registry>>>,
    folders: BTreeMap<String, Configured>,
    /// The folder a card already names, so one card has one folder.
    cards: BTreeMap<u64, String>,
    /// The branch each place was opened on.
    branches: BTreeMap<(String, u64), String>,
}

/// The adapter under its singular name.
pub type GitFolder = GitFolders;
/// The adapter named for the places it hands out.
pub type FolderPlaces = GitFolders;
/// The adapter under the undertaking's word for the practice.
pub type ForgeFolders = GitFolders;
/// The adapter named for the places it hands out, in the singular.
pub type GitPlace = GitFolders;
/// The adapter under the port's plural name.
pub type Places = GitFolders;
/// The adapter by the word the service uses for its own source adapter's
/// sibling.
pub type FolderPort = GitFolders;

impl GitFolders {
    /// The adapter whose fallback place root is `places`. A folder registered
    /// with its own root uses that root; an unregistered folder path uses
    /// `places/<folder>/<card>`.
    #[must_use]
    pub fn new(places: impl Into<PathBuf>) -> GitFolders {
        GitFolders {
            places: places.into(),
            registry: None,
            folders: BTreeMap::new(),
            cards: BTreeMap::new(),
            branches: BTreeMap::new(),
        }
    }

    /// The same, with a [`Location`] root.
    #[must_use]
    pub fn at(places: impl Into<Location>) -> GitFolders {
        match places.into() {
            Location::Local(path) | Location::Path(path) => GitFolders::new(path),
            Location::Remote(name) => GitFolders::new(PathBuf::from(name)),
        }
    }

    /// The same adapter, following `registry`: each call reads the folder it
    /// names there, so a folder added after the adapter was made is known at
    /// once and a removed one is unknown at once (`FOLD-calls`).
    #[must_use]
    pub fn following(mut self, registry: Arc<Mutex<Registry>>) -> GitFolders {
        self.registry = Some(registry);
        self
    }

    /// Registers a folder resource's body at this adapter.
    ///
    /// # Errors
    ///
    /// Words for a folder body with no local location, no place root, or a
    /// place root inside the folder.
    pub fn register(&mut self, folder: &thread_flow_service::resources::Folder) -> io::Result<()> {
        folder
            .check()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
        let setting = self.of_body(folder)?;
        self.folders.insert(folder.id.clone(), setting);
        Ok(())
    }

    /// Registers a folder resource under its shorter name.
    ///
    /// # Errors
    ///
    /// As [`GitFolders::register`].
    pub fn add(&mut self, folder: &thread_flow_service::resources::Folder) -> io::Result<()> {
        self.register(folder)
    }

    /// Registers one folder by its parts, without a resource body.
    ///
    /// # Errors
    ///
    /// When the place root is inside the folder.
    pub fn add_folder(
        &mut self,
        id: &str,
        location: impl Into<PathBuf>,
        branch: &str,
        place_root: impl Into<PathBuf>,
    ) -> io::Result<()> {
        self.put(
            id.to_owned(),
            location.into(),
            None,
            branch,
            Some(place_root.into()),
        )
    }

    /// Registers one folder by its id, location, and branch, using the
    /// adapter's fallback root and the folder's id under it.
    ///
    /// # Errors
    ///
    /// When the place root is inside the folder.
    pub fn register_folder(
        &mut self,
        id: &str,
        location: impl Into<PathBuf>,
        branch: &str,
    ) -> io::Result<()> {
        let root = self.places.join(id);
        self.add_folder(id, location, branch, root)
    }

    fn put(
        &mut self,
        id: String,
        location: PathBuf,
        remote: Option<String>,
        branch: &str,
        place_root: Option<PathBuf>,
    ) -> io::Result<()> {
        let setting = settle(&id, &location, remote, branch, place_root)?;
        self.folders.insert(id, setting);
        Ok(())
    }

    /// A folder resource's body as the adapter reaches it. The body is one
    /// the service already checked (`FOLD-validate`), so a location that has
    /// since gone fails as `FOLD-gone` says. A body that names no place root
    /// gets one under the adapter's own, unless that lies inside the folder
    /// itself: then the folder hosts no place (`FOLD-body`).
    fn of_body(&self, folder: &thread_flow_service::resources::Folder) -> io::Result<Configured> {
        let location = folder.location.path().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                format!("the folder {} has no path on this device", folder.id),
            )
        })?;
        let named = folder.place_root.as_ref().and_then(Location::path);
        let setting = settle(
            &folder.id,
            location,
            folder.remote.clone(),
            &folder.branch,
            named.map(Path::to_path_buf),
        )?;
        let own = self.places.join(&folder.id);
        let place_root = setting
            .place_root
            .or_else(|| (!own.starts_with(&setting.location)).then_some(own));
        Ok(Configured {
            resource: true,
            place_root,
            ..setting
        })
    }

    /// The setting of the folder `folder` names, when the adapter knows one.
    /// An adapter that follows a registry reads the folder there on every
    /// call, and then a setting a resource's body made stands for nothing:
    /// a folder the registry no longer holds is unknown (`FOLD-calls`).
    fn known(&self, folder: &str) -> io::Result<Option<Configured>> {
        let Some(registry) = &self.registry else {
            return Ok(self.folders.get(folder).cloned());
        };
        let body = registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .folder(folder)
            .cloned();
        match body {
            Some(body) => self.of_body(&body).map(Some),
            None => Ok(self
                .folders
                .get(folder)
                .filter(|setting| !setting.resource)
                .cloned()),
        }
    }

    /// The setting for `folder`, or an unregistered folder path as its own
    /// folder, rooted at the adapter's fallback root.
    fn configure(&mut self, folder: &str) -> io::Result<Configured> {
        if let Some(found) = self.known(folder)? {
            return Ok(found);
        }
        let location = PathBuf::from(folder);
        if !location.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("there is no folder {folder}"),
            ));
        }
        let name = location
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("folder");
        let root = self.places.join(name);
        let branch = default_branch(&location)?;
        let setting = settle(folder, &location, None, &branch, Some(root))?;
        self.folders.insert(folder.to_owned(), setting.clone());
        Ok(setting)
    }

    fn place_path(&self, folder: &str, card: u64) -> io::Result<PathBuf> {
        let setting = self.known(folder)?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("there is no folder {folder}"),
            )
        })?;
        let root = setting.place_root.as_ref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                format!("the folder {folder} holds Thread Flow's own data, so name a folder outside it for the cards' places"),
            )
        })?;
        Ok(root.join(card.to_string()))
    }

    fn remember_card(&mut self, folder: &str, card: u64) -> io::Result<()> {
        if let Some(other) = self.cards.get(&card)
            && other != folder
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("the card {card} already names the folder {other}"),
            ));
        }
        self.cards.insert(card, folder.to_owned());
        Ok(())
    }
}

impl Folder for GitFolders {
    fn open(&mut self, folder: &str, rev: &str, card: u64) -> io::Result<Place> {
        let setting = self.configure(folder)?;
        if !setting.location.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the folder {} is gone", setting.location.display()),
            ));
        }
        if !is_git(&setting.location) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "the folder {} cannot hold a worktree",
                    setting.location.display()
                ),
            ));
        }
        let place_root = setting.place_root.as_ref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                format!("the folder {folder} holds Thread Flow's own data, so name a folder outside it for the cards' places"),
            )
        })?;
        self.remember_card(folder, card)?;
        fs::create_dir_all(place_root)?;
        let place = place_root.join(card.to_string());
        if place.exists() {
            if is_git(&place) {
                let head = git(&place, &["rev-parse", "HEAD"])?;
                let branch = self
                    .branches
                    .get(&(folder.to_owned(), card))
                    .cloned()
                    .unwrap_or_else(|| setting.branch.clone());
                return Ok(Place {
                    root: Location::Local(place),
                    head,
                    branch,
                });
            }
            if fs::read_dir(&place)?.next().is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "the place {} is not empty and is no worktree",
                        place.display()
                    ),
                ));
            }
            fs::remove_dir(&place)?;
        }
        let rev = if rev.trim().is_empty() {
            if setting.branch.trim().is_empty() {
                default_branch(&setting.location)?
            } else {
                setting.branch.clone()
            }
        } else {
            rev.to_owned()
        };
        let place_text = place.to_string_lossy().into_owned();
        let fetched = git(&setting.location, &["fetch", "--all", "--prune"]);
        drop(fetched);
        git(
            &setting.location,
            &["worktree", "add", "--detach", &place_text, &rev],
        )?;
        let head = git(&place, &["rev-parse", "HEAD"])?;
        let branch = branch_at(&setting.location, &rev).unwrap_or_else(|| setting.branch.clone());
        self.branches
            .insert((folder.to_owned(), card), branch.clone());
        Ok(Place {
            root: Location::Local(place),
            head,
            branch,
        })
    }

    fn head(&self, folder: &str, card: u64) -> io::Result<Head> {
        let place = self.place_path(folder, card)?;
        if !place.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the card {card} has no place in {folder}"),
            ));
        }
        let sha = git(&place, &["rev-parse", "HEAD"])?;
        let branch = self
            .branches
            .get(&(folder.to_owned(), card))
            .cloned()
            .or_else(|| {
                self.known(folder)
                    .ok()
                    .flatten()
                    .map(|setting| setting.branch)
            })
            .unwrap_or_default();
        Ok(Head { sha, branch })
    }

    fn commit(&mut self, folder: &str, card: u64, message: &str) -> io::Result<Committed> {
        let place = self.place_path(folder, card)?;
        if !place.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the card {card} has no place in {folder}"),
            ));
        }
        git(&place, &["add", "--all"])?;
        let status = git(&place, &["status", "--porcelain"])?;
        if status.is_empty() {
            return Ok(Committed::Nothing);
        }
        git(&place, &["commit", "--quiet", "-m", message])?;
        let sha = git(&place, &["rev-parse", "HEAD"])?;
        Ok(Committed::Sha(sha))
    }

    fn push(&mut self, folder: &str, card: u64, branch: &str, sha: &str) -> io::Result<()> {
        let setting = self.configure(folder)?;
        if branch.trim().is_empty() || branch == setting.branch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "a folder's default branch {} is not pushed by a card",
                    setting.branch
                ),
            ));
        }
        if branch.starts_with('+') || sha.starts_with('+') || branch.contains("--force") {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "a force push is refused",
            ));
        }
        let place = self.place_path(folder, card)?;
        if !place.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the card {card} has no place in {folder}"),
            ));
        }
        git(&place, &["cat-file", "-e", &format!("{sha}^{{commit}}")])?;
        let remote = setting
            .remote
            .clone()
            .unwrap_or_else(|| setting.location.to_string_lossy().into_owned());
        let refspec = format!("{sha}:refs/heads/{branch}");
        git(&place, &["push", &remote, &refspec])?;
        Ok(())
    }

    fn merge(&mut self, folder: &str, branch: &str, sha: &str) -> io::Result<Merge> {
        let at = self.configure(folder)?.location;
        if !is_git(&at) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("the folder {} cannot land a merge", at.display()),
            ));
        }
        git(&at, &["cat-file", "-e", &format!("{sha}^{{commit}}")])?;
        let target = format!("refs/heads/{branch}");
        let known = crate::git::run(&at, &["show-ref", "--verify", "--quiet", &target])?;
        if !known.status.success() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the folder {} has no branch {branch}", at.display()),
            ));
        }
        if is_ancestor(&at, sha, &target)? {
            return Ok(Merge::Already);
        }
        let new = if is_ancestor(&at, &target, sha)? {
            sha.to_owned()
        } else {
            match joined(&at, &target, branch, sha)? {
                Ok(new) => new,
                Err(files) => return Ok(Merge::Conflict(files)),
            }
        };
        advance(&at, &target, &new).map_err(|err| {
            io::Error::new(
                err.kind(),
                format!(
                    "nothing was changed, because {branch} of {} is in use. Commit what git names \
                     below or put it aside, then accept again. {err}",
                    at.display()
                ),
            )
        })?;
        Ok(Merge::Done)
    }

    fn diff(&self, folder: &str, card: u64) -> io::Result<String> {
        let place = self.place_path(folder, card)?;
        if !place.is_dir() {
            return Ok(String::new());
        }
        let base = self.known(folder)?.unwrap_or_default().branch;
        // No program of the folder's own settings runs to make the text.
        git(
            &place,
            &[
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                &format!("refs/heads/{base}...HEAD"),
                "--",
            ],
        )
    }

    fn forget(&mut self, folder: &str, card: u64) -> io::Result<()> {
        let setting = self.configure(folder)?;
        let Some(place_root) = setting.place_root.as_ref() else {
            return Ok(());
        };
        let place = place_root.join(card.to_string());
        self.branches.remove(&(folder.to_owned(), card));
        self.cards
            .retain(|named, other| *named != card || other != folder);
        if !place.exists() {
            return Ok(());
        }
        let place_text = place.to_string_lossy().into_owned();
        let removed = git(
            &setting.location,
            &["worktree", "remove", "--force", &place_text],
        );
        if removed.is_err() {
            fs::remove_dir_all(&place)?;
            let pruned = git(&setting.location, &["worktree", "prune"]);
            drop(pruned);
        }
        Ok(())
    }

    fn observe(
        &mut self,
        folder: &str,
        after: Option<&Cursor>,
    ) -> io::Result<(Vec<OutsideEvent>, Cursor)> {
        let setting = self.configure(folder)?;
        if !is_git(&setting.location) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "the folder {} has no history to observe",
                    setting.location.display()
                ),
            ));
        }
        let now = tips(&setting.location)?;
        let Some(before) = after else {
            return Ok((Vec::new(), now));
        };
        let pushed = now
            .iter()
            .filter(|&(name, sha)| before.get(name) != Some(sha))
            .map(|(name, sha)| OutsideKind::Pushed {
                branch: short(name).to_owned(),
                sha: sha.clone(),
            });
        let target = format!("refs/heads/{}", setting.branch);
        let landed = match (before.get(&target), now.get(&target)) {
            (Some(old), Some(new)) => gained(&setting.location, old, new)?,
            _ => BTreeSet::new(),
        };
        // A branch deleted since the last look may have landed first.
        let gone = before.iter().filter(|&(name, _)| !now.contains_key(name));
        let merged = now
            .iter()
            .chain(gone)
            .filter(|&(name, sha)| short(name) != setting.branch && landed.contains(sha))
            .map(|(name, sha)| OutsideKind::Merged {
                branch: short(name).to_owned(),
                sha: sha.clone(),
            });
        let events = pushed
            .chain(merged)
            .map(|kind| {
                let id = format!("{}@{}", kind.branch().unwrap_or_default(), kind.sha());
                OutsideEvent::new(folder, id, kind)
            })
            .collect();
        Ok((events, now))
    }
}

/// The commit that joins `sha` into the branch `target`, or the files the two
/// disagree on. It is made in git's own store: no checkout, no index, and no
/// branch changes.
fn joined(
    folder: &Path,
    target: &str,
    branch: &str,
    sha: &str,
) -> io::Result<Result<Sha, Vec<PathBuf>>> {
    let out = crate::git::run(
        folder,
        &[
            "-c",
            "core.quotePath=false",
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            target,
            sha,
        ],
    )?;
    let said = String::from_utf8_lossy(&out.stdout);
    let mut lines = said.lines();
    let tree = lines.next().unwrap_or_default();
    match out.status.code() {
        Some(0) => {
            let message = format!("Merge commit '{sha}' into {branch}");
            let args = ["commit-tree", tree, "-p", target, "-p", sha, "-m", &message];
            git(folder, &args).map(Ok)
        }
        Some(1) => Ok(Err(lines.map(PathBuf::from).collect())),
        _ => Err(io::Error::other(format!(
            "git merge-tree in {}: {}",
            folder.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))),
    }
}

/// Moves the branch `target` on to `new`, which holds it. The checkout moves
/// with it when it stands on that branch, and git refuses before it writes
/// over anything uncommitted. When it stands elsewhere, only the branch
/// moves: a fetch from the folder itself refuses a branch another worktree
/// has, one in the middle of a rebase, and one that went on meanwhile.
fn advance(folder: &Path, target: &str, new: &str) -> io::Result<()> {
    let head = crate::git::run(folder, &["symbolic-ref", "--quiet", "HEAD"])?;
    if String::from_utf8_lossy(&head.stdout).trim() == target {
        git(folder, &["merge", "--ff-only", "--no-autostash", new])?;
    } else {
        let refspec = format!("{new}:{target}");
        git(
            folder,
            &[
                "-c",
                "protocol.version=2",
                "fetch",
                "--quiet",
                "--no-write-fetch-head",
                "--no-tags",
                "--no-prune",
                "--no-recurse-submodules",
                "--no-auto-maintenance",
                ".",
                &refspec,
            ],
        )?;
    }
    Ok(())
}

/// The commit each branch of `folder` stands on, by the branch's full name:
/// its own branches and those it knows of its remotes. A name that only
/// points at another branch, as a remote's `HEAD` does, is left out.
fn tips(folder: &Path) -> io::Result<Cursor> {
    let listed = git(
        folder,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname) %(symref)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    Ok(listed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let tip = (words.next()?.to_owned(), words.next()?.to_owned());
            words.next().is_none().then_some(tip)
        })
        .collect())
}

/// A branch's name without where it is kept: `card-7` for
/// `refs/heads/card-7` and for `refs/remotes/origin/card-7`.
fn short(name: &str) -> &str {
    name.strip_prefix("refs/heads/")
        .or_else(|| {
            name.strip_prefix("refs/remotes/")
                .and_then(|rest| rest.split_once('/'))
                .map(|(_, branch)| branch)
        })
        .unwrap_or(name)
}

/// The commits a branch gained by moving from `old` to `new`. A commit git
/// no longer has says nothing about what is new, so a branch rewritten away
/// from it gained none.
fn gained(folder: &Path, old: &str, new: &str) -> io::Result<BTreeSet<Sha>> {
    if old == new {
        return Ok(BTreeSet::new());
    }
    let known = crate::git::run(folder, &["cat-file", "-e", &format!("{old}^{{commit}}")])?;
    if !known.status.success() {
        return Ok(BTreeSet::new());
    }
    let listed = git(folder, &["rev-list", &format!("{old}..{new}")])?;
    Ok(listed.lines().map(str::to_owned).collect())
}

/// One folder's setting from its parts, with its real location and a place
/// root that exists and is outside it.
fn settle(
    id: &str,
    location: &Path,
    remote: Option<String>,
    branch: &str,
    place_root: Option<PathBuf>,
) -> io::Result<Configured> {
    if !location.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("the folder {} is not at {}", id, location.display()),
        ));
    }
    // Made real by the system part, in the form `git` reads
    // (`design/seams/system.md`, "A path made real").
    let real = real_path(location).map_err(|err| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("the folder {} cannot be read: {err}", location.display()),
        )
    })?;
    let root = match place_root {
        Some(root) => {
            let root = real_path(&root).or_else(|_| {
                fs::create_dir_all(&root)?;
                real_path(&root)
            })?;
            if root.starts_with(&real) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "the place root {} is inside the folder {}",
                        root.display(),
                        real.display()
                    ),
                ));
            }
            Some(root)
        }
        None => None,
    };
    Ok(Configured {
        location: real,
        remote,
        branch: branch.to_owned(),
        place_root: root,
        resource: false,
    })
}

/// The output of git in `folder`, or the error git printed.
fn git(folder: &Path, args: &[&str]) -> io::Result<String> {
    crate::git::text(folder, args)
}

fn is_git(folder: &Path) -> bool {
    crate::git::is_work_tree(folder)
}

fn is_ancestor(folder: &Path, older: &str, newer: &str) -> io::Result<bool> {
    let out = crate::git::run(folder, &["merge-base", "--is-ancestor", older, newer])?;
    Ok(out.status.success())
}

fn default_branch(folder: &Path) -> io::Result<String> {
    let branch = git(folder, &["symbolic-ref", "--short", "HEAD"])?;
    if branch.is_empty() {
        Ok(String::from("main"))
    } else {
        Ok(branch)
    }
}

fn branch_at(folder: &Path, rev: &str) -> Option<String> {
    let check = crate::git::run(
        folder,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{rev}"),
        ],
    )
    .ok()?;
    if check.status.success() {
        return Some(rev.to_owned());
    }
    let out = crate::git::run(folder, &["rev-parse", "--abbrev-ref", rev]).ok()?;
    if !out.status.success() {
        return None;
    }
    let branch = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if branch == "HEAD" || branch.is_empty() {
        None
    } else {
        Some(branch)
    }
}
