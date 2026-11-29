// SPDX-License-Identifier: LicenseRef-Proprietary
//! A folder's place: the real location where one card's work on one folder
//! happens, and the git calls that move work from that place into the folder
//! (`specs/06-resources.md`, `FOLD-*`).
//!
//! A folder is a resource: its own working folder, repository, or document
//! set. A place is not a cache and not a virtual path. It is a worktree under
//! a configured root, so the working folder is real to every tool a run uses.
//! The root is a [`Location`], not a path: a local path is one implementation
//! of a location, and a later root may be somewhere else.
//!
//! The contract is git-only and has seven calls. It holds no gate: a gate is
//! the service's [`crate::Runner`]'s business, not this adapter's opinion.

use std::ffi::OsStr;
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A commit's identity, as git writes it.
pub type Sha = String;

/// Where an observation starts: the number of commits seen the last time.
pub type Cursor = u64;

/// Where a folder, a place, or a place root is.
///
/// A local path is one implementation of a location. A later root may be a
/// cloud folder, so the type does not make a local path the only answer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Location {
    /// A place on this device.
    Local(PathBuf),
    /// A place on this device, under the other word a caller may use.
    Path(PathBuf),
    /// Somewhere reached another way, named as its provider names it.
    Remote(String),
}

impl Serialize for Location {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Location::Local(path) | Location::Path(path) => {
                serializer.serialize_str(&path.to_string_lossy())
            }
            Location::Remote(name) => {
                use serde::ser::SerializeMap;
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("remote", name)?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Location {
    fn deserialize<D>(deserializer: D) -> Result<Location, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::Error;
        let value = serde_json::Value::deserialize(deserializer)?;
        match value {
            serde_json::Value::String(text) => Ok(Location::Local(PathBuf::from(text))),
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::String(text)) = map.get("remote") {
                    return Ok(Location::Remote(text.clone()));
                }
                for key in ["local", "path", "Local", "Path"] {
                    if let Some(serde_json::Value::String(text)) = map.get(key) {
                        return Ok(Location::Local(PathBuf::from(text)));
                    }
                }
                Err(D::Error::custom("a location is a path or a remote name"))
            }
            _ => Err(D::Error::custom("a location is a path or a remote name")),
        }
    }
}

impl Location {
    /// A location on this device.
    #[must_use]
    pub fn local(path: impl Into<PathBuf>) -> Location {
        Location::Local(path.into())
    }

    /// A location reached another way.
    #[must_use]
    pub fn remote(name: impl Into<String>) -> Location {
        Location::Remote(name.into())
    }

    /// The local path, when this location is one.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match self {
            Location::Local(path) | Location::Path(path) => Some(path),
            Location::Remote(_) => None,
        }
    }

    /// Whether this location is a local path.
    #[must_use]
    pub fn is_local(&self) -> bool {
        matches!(self, Location::Local(_) | Location::Path(_))
    }

    /// The local path, or the empty path for a location that is not local.
    #[must_use]
    pub fn as_path(&self) -> &Path {
        self.path().unwrap_or_else(|| Path::new(""))
    }
}

impl Deref for Location {
    type Target = Path;

    /// The local path, or the empty path for a location that is not local.
    /// A caller that must have a path asks [`Location::path`] first.
    fn deref(&self) -> &Path {
        self.as_path()
    }
}

impl AsRef<Path> for Location {
    fn as_ref(&self) -> &Path {
        self.as_path()
    }
}

impl AsRef<OsStr> for Location {
    fn as_ref(&self) -> &OsStr {
        self.as_path().as_os_str()
    }
}

impl From<PathBuf> for Location {
    fn from(path: PathBuf) -> Location {
        Location::Local(path)
    }
}

impl From<&Path> for Location {
    fn from(path: &Path) -> Location {
        Location::Local(path.to_path_buf())
    }
}

impl From<&str> for Location {
    fn from(name: &str) -> Location {
        Location::Local(PathBuf::from(name))
    }
}

impl From<String> for Location {
    fn from(name: String) -> Location {
        Location::Local(PathBuf::from(name))
    }
}

impl PartialEq<Path> for Location {
    fn eq(&self, other: &Path) -> bool {
        self.path() == Some(other)
    }
}

impl PartialEq<PathBuf> for Location {
    fn eq(&self, other: &PathBuf) -> bool {
        self.path() == Some(other.as_path())
    }
}

impl PartialEq<&Path> for Location {
    fn eq(&self, other: &&Path) -> bool {
        self.path() == Some(*other)
    }
}

impl PartialEq<&str> for Location {
    fn eq(&self, other: &&str) -> bool {
        self.path() == Some(Path::new(other))
    }
}

impl std::fmt::Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Location::Local(path) | Location::Path(path) => write!(f, "{}", path.display()),
            Location::Remote(name) => write!(f, "{name}"),
        }
    }
}

/// The card's place at one revision: a real folder, its head, and the branch
/// its work lands on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The real location the card's run works in.
    pub root: Location,
    /// The commit the place stands on.
    pub head: Sha,
    /// The branch the place's work pushes to.
    pub branch: String,
}

impl Place {
    /// The place's head as the [`Head`] call answers it.
    #[must_use]
    pub fn head(&self) -> Head {
        Head {
            sha: self.head.clone(),
            branch: self.branch.clone(),
        }
    }
}

/// A place's commit and branch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    /// The commit the place stands on.
    pub sha: Sha,
    /// The branch the place's work pushes to.
    pub branch: String,
}

/// What a commit did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Committed {
    /// The place had nothing to commit.
    Nothing,
    /// The place made this commit.
    Sha(Sha),
}

impl Committed {
    /// The commit's sha, when it made one.
    #[must_use]
    pub fn sha(&self) -> Option<&str> {
        match self {
            Committed::Nothing => None,
            Committed::Sha(sha) => Some(sha),
        }
    }

    /// Whether the place had nothing to commit.
    #[must_use]
    pub fn is_nothing(&self) -> bool {
        matches!(self, Committed::Nothing)
    }
}

/// How a merge ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Merge {
    /// The commit landed on the folder.
    Done,
    /// The folder already held the commit, so nothing landed again.
    Already,
    /// These paths moved under the commit; the folder is as it was.
    Conflict(Vec<PathBuf>),
}

/// One thing that happened to a folder outside Thread Flow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    /// The commit the fact names.
    pub sha: Sha,
    /// The branch it moved, when the fact names one.
    pub branch: String,
    /// Its subject, for a person who reads the facts.
    pub message: String,
}

/// What happened outside, as the core applies it (`OUT-*`).
///
/// The kind names the fact and carries the sha the fact is about. The
/// external id is the fact's own name at its source, so a poller, a webhook,
/// and a retry that deliver the same fact once more meet the same key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutsideEvent {
    /// The folder the fact is about.
    pub folder: String,
    /// The fact's id at its source.
    pub external_id: String,
    /// The fact itself.
    pub kind: OutsideKind,
}

impl OutsideEvent {
    /// A fact about `folder`, named `external_id` at its source.
    #[must_use]
    pub fn new(
        folder: impl Into<String>,
        external_id: impl Into<String>,
        kind: OutsideKind,
    ) -> Self {
        OutsideEvent {
            folder: folder.into(),
            external_id: external_id.into(),
            kind,
        }
    }

    /// The fact's id at its source, under the shorter name.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.external_id
    }

    /// The sha the fact is about, empty when it names none.
    #[must_use]
    pub fn sha(&self) -> &str {
        self.kind.sha()
    }

    /// The key the core applies a fact once by: `(folder, kind, external id,
    /// sha)` (`OUT-once`).
    #[must_use]
    pub fn key(&self) -> String {
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}",
            self.folder,
            self.kind.word(),
            self.external_id,
            self.sha()
        )
    }
}

/// What happened to a card's work outside, in the words the core applies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum OutsideKind {
    /// The branch exists.
    Pushed {
        /// The branch that moved.
        branch: String,
        /// The sha the branch holds.
        sha: Sha,
    },
    /// The gate for that sha passed.
    GatePassed {
        /// The sha the gate ran on.
        sha: Sha,
        /// The gate entry's own name or words.
        entry: String,
    },
    /// The gate for that sha failed.
    GateFailed {
        /// The sha the gate ran on.
        sha: Sha,
        /// The end of the gate's output.
        log_tail: String,
    },
    /// A person was asked to review.
    ReviewAsked {
        /// Who was asked.
        who: String,
    },
    /// A person approved that sha.
    ReviewApproved {
        /// Who approved it.
        who: String,
        /// The sha they approved.
        sha: Sha,
    },
    /// The default branch moved.
    Merged {
        /// The sha the default branch holds.
        sha: Sha,
    },
    /// The work was dropped.
    Closed {
        /// Why it was dropped.
        why: String,
    },
}

impl OutsideKind {
    /// The kind's stable word, part of the applied key.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            OutsideKind::Pushed { .. } => "pushed",
            OutsideKind::GatePassed { .. } => "gate-passed",
            OutsideKind::GateFailed { .. } => "gate-failed",
            OutsideKind::ReviewAsked { .. } => "review-asked",
            OutsideKind::ReviewApproved { .. } => "review-approved",
            OutsideKind::Merged { .. } => "merged",
            OutsideKind::Closed { .. } => "closed",
        }
    }

    /// The sha the kind carries, empty when it carries none.
    #[must_use]
    pub fn sha(&self) -> &str {
        match self {
            OutsideKind::Pushed { sha, .. }
            | OutsideKind::GatePassed { sha, .. }
            | OutsideKind::GateFailed { sha, .. }
            | OutsideKind::ReviewApproved { sha, .. }
            | OutsideKind::Merged { sha } => sha,
            OutsideKind::ReviewAsked { .. } | OutsideKind::Closed { .. } => "",
        }
    }
}

impl From<Fact> for OutsideKind {
    /// A fact from a folder's history as the event the core applies. A fact
    /// on the default branch is a merge; any other is a push.
    fn from(fact: Fact) -> OutsideKind {
        if fact.branch == "main" || fact.branch == "master" {
            OutsideKind::Merged { sha: fact.sha }
        } else {
            OutsideKind::Pushed {
                branch: fact.branch,
                sha: fact.sha,
            }
        }
    }
}

/// The seven git calls one folder answers (`FOLD-place`).
///
/// The call names are the contract's words; the port has one trait for the
/// outside thing that keeps folders. `service` depends on this trait and
/// never on git. The program's git adapter lives in `server`; the fake lives
/// in `testkit`.
pub trait Folder {
    /// The card's place at `rev`, made when it has none and kept when it has
    /// one. A folder that cannot accommodate a worktree answers
    /// [`io::ErrorKind::Unsupported`].
    ///
    /// # Errors
    ///
    /// [`io::ErrorKind::Unsupported`] for a document set or no place root;
    /// [`io::ErrorKind::NotFound`] when the folder's location is gone; or
    /// when git or the device refuses.
    fn open(&mut self, folder: &str, rev: &str, card: u64) -> io::Result<Place>;

    /// The place's commit and branch.
    ///
    /// # Errors
    ///
    /// When the folder or the place is gone, or git refuses.
    fn head(&self, folder: &str, card: u64) -> io::Result<Head>;

    /// Commits the place's work, staging it first, and says what it did.
    ///
    /// # Errors
    ///
    /// When the folder or the place is gone, or git refuses.
    fn commit(&mut self, folder: &str, card: u64, message: &str) -> io::Result<Committed>;

    /// Pushes the place's `sha` to `branch`. The folder's default branch and
    /// a force push are refused.
    ///
    /// # Errors
    ///
    /// [`io::ErrorKind::PermissionDenied`] for the default branch or a force;
    /// otherwise when the folder, the place, or the remote refuses.
    fn push(&mut self, folder: &str, card: u64, branch: &str, sha: &str) -> io::Result<()>;

    /// Lands `sha` on `branch` in the folder itself. `Already` is the
    /// idempotency answer: one `(folder, branch, sha)` lands once.
    ///
    /// # Errors
    ///
    /// When the folder is gone or git refuses. A conflict is no error.
    fn merge(&mut self, folder: &str, branch: &str, sha: &str) -> io::Result<Merge>;

    /// Removes the card's place and keeps the branch.
    ///
    /// # Errors
    ///
    /// When the folder is gone or git refuses.
    fn forget(&mut self, folder: &str, card: u64) -> io::Result<()>;

    /// What happened to the folder outside since `after`, and the cursor the
    /// next observation starts at.
    ///
    /// # Errors
    ///
    /// When the folder is gone or git refuses.
    fn observe(&mut self, folder: &str, after: Cursor) -> io::Result<(Vec<Fact>, Cursor)>;

    /// The same observation as the core's outside events. An adapter that
    /// knows more than a commit, such as a gate's result, overrides this;
    /// the default reads [`Folder::observe`] and maps each fact by its
    /// branch.
    ///
    /// # Errors
    ///
    /// As [`Folder::observe`].
    fn observe_events(
        &mut self,
        folder: &str,
        after: Cursor,
    ) -> io::Result<(Vec<OutsideEvent>, Cursor)> {
        let (facts, next) = self.observe(folder, after)?;
        let events = facts
            .into_iter()
            .map(|fact| {
                let sha = fact.sha.clone();
                OutsideEvent::new(folder, sha, fact.into())
            })
            .collect();
        Ok((events, next))
    }
}

/// The same seam under its plural name, as a port that answers folders.
pub use self::Folder as Folders;
/// The same seam under the name the undertaking gives the work.
pub use self::Folder as Forge;
/// The same seam named for the places it hands out.
pub use self::Folder as Places;
/// The same seam named as a port.
pub use self::Folder as FolderPort;

/// The file name of a card's place under its folder root. The place is a
/// function of the root and the card number only.
#[must_use]
pub fn place_name(card: u64) -> String {
    card.to_string()
}
