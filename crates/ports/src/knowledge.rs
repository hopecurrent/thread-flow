// SPDX-License-Identifier: LicenseRef-Proprietary
//! A knowledge base's reading surface: an index over one or more folders, what
//! it may say, and what it may never say (`specs/10-knowledge.md`, `KB-*`;
//! `design/seams/knowledge.md`).
//!
//! The folders are the authority. An index is derived, rebuildable, and kept
//! under the data folder. Every answer is a pointer with a revision on it, so
//! a reader can check the claim against the source. There is no message here
//! that carries a file's content without its folder, path, revision, and
//! lines.

use std::io;

use serde::{Deserialize, Serialize};

/// A revision an index stands on: a git commit for a folder with a place, or
/// the digest of a document set's file tree.
pub type Rev = String;

/// How an index finds a query in the folders it covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IndexKind {
    /// A deterministic word index with the lines each word is on.
    #[default]
    Lexical,
    /// An index over model embeddings. It answers the same hit shape.
    Embedding,
}

impl IndexKind {
    /// The word the store and the screens keep.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            IndexKind::Lexical => "lexical",
            IndexKind::Embedding => "embedding",
        }
    }

    /// The kind a stored word names.
    ///
    /// # Errors
    ///
    /// Words for a word that names no index kind.
    pub fn named(word: &str) -> Result<IndexKind, String> {
        match word {
            "lexical" => Ok(IndexKind::Lexical),
            "embedding" => Ok(IndexKind::Embedding),
            other => Err(format!(
                "the index kind {other:?} is not lexical or embedding"
            )),
        }
    }
}

/// Where a knowledge base's index stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IndexCondition {
    /// Every covered folder is still at the revision indexed.
    Fresh,
    /// A covered folder moved, or the base was never indexed.
    Stale,
    /// An index run is under way.
    Rebuilding,
    /// The last index run failed. The previous index, when there is one, still
    /// answers.
    Failed,
}

impl IndexCondition {
    /// The word the store and the screens keep.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            IndexCondition::Fresh => "fresh",
            IndexCondition::Stale => "stale",
            IndexCondition::Rebuilding => "rebuilding",
            IndexCondition::Failed => "failed",
        }
    }

    /// The condition a stored word names.
    ///
    /// # Errors
    ///
    /// Words for a word that names no condition.
    pub fn named(word: &str) -> Result<IndexCondition, String> {
        match word {
            "fresh" => Ok(IndexCondition::Fresh),
            "stale" => Ok(IndexCondition::Stale),
            "rebuilding" => Ok(IndexCondition::Rebuilding),
            "failed" => Ok(IndexCondition::Failed),
            other => Err(format!(
                "the index state {other:?} is not fresh, stale, rebuilding, or failed"
            )),
        }
    }
}

/// The condition under the shorter name the specification uses.
pub type State = IndexCondition;

/// The condition each folder was indexed at.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FolderRev {
    /// The folder resource the revision belongs to.
    #[serde(alias = "id", alias = "name")]
    pub folder: String,
    /// The revision the index was built from.
    #[serde(default)]
    pub rev: Rev,
}

/// A folder's indexed revision under its other name.
pub type FolderIndex = FolderRev;
/// A folder's indexed revision under the name a status row uses.
pub type IndexedFolder = FolderRev;

/// Where a knowledge base stands, and the revision each covered folder was
/// last indexed at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexState {
    /// The condition.
    pub state: IndexCondition,
    /// The revision each covered folder was last indexed at.
    #[serde(default)]
    pub folders: Vec<FolderRev>,
    /// Why a failed run failed, when there is a reason to show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[allow(
    non_upper_case_globals,
    reason = "the specification names the four states in lower case; the constants keep its spelling beside them"
)]
impl IndexState {
    /// Every covered folder is still at the revision indexed.
    pub const Fresh: IndexCondition = IndexCondition::Fresh;
    /// A covered folder moved, or the base was never indexed.
    pub const Stale: IndexCondition = IndexCondition::Stale;
    /// An index run is under way.
    pub const Rebuilding: IndexCondition = IndexCondition::Rebuilding;
    /// The last index run failed.
    pub const Failed: IndexCondition = IndexCondition::Failed;

    /// A state with no folder and no reason.
    #[must_use]
    pub fn new(state: IndexCondition) -> IndexState {
        IndexState {
            state,
            folders: Vec::new(),
            reason: None,
        }
    }

    /// A fresh state at `folders`.
    #[must_use]
    pub fn fresh(folders: Vec<FolderRev>) -> IndexState {
        IndexState {
            state: IndexCondition::Fresh,
            folders,
            reason: None,
        }
    }

    /// A stale state at the revisions the previous index held.
    #[must_use]
    pub fn stale(folders: Vec<FolderRev>) -> IndexState {
        IndexState {
            state: IndexCondition::Stale,
            folders,
            reason: None,
        }
    }

    /// A failed state with `reason`.
    #[must_use]
    pub fn failed(reason: impl Into<String>) -> IndexState {
        IndexState {
            state: IndexCondition::Failed,
            folders: Vec::new(),
            reason: Some(reason.into()),
        }
    }

    /// A rebuilding state at the revisions the previous index held.
    #[must_use]
    pub fn rebuilding(folders: Vec<FolderRev>) -> IndexState {
        IndexState {
            state: IndexCondition::Rebuilding,
            folders,
            reason: None,
        }
    }

    /// The condition alone.
    #[must_use]
    pub fn condition(&self) -> IndexCondition {
        self.state
    }

    /// Whether every covered folder is fresh.
    #[must_use]
    pub fn is_fresh(&self) -> bool {
        self.state == IndexCondition::Fresh
    }

    /// The revision one folder was indexed at, when the state names it.
    #[must_use]
    pub fn rev_of(&self, folder: &str) -> Option<&Rev> {
        self.folders
            .iter()
            .find(|one| one.folder == folder)
            .map(|one| &one.rev)
    }
}

impl PartialEq<IndexCondition> for IndexState {
    fn eq(&self, other: &IndexCondition) -> bool {
        self.state == *other
    }
}

impl PartialEq<IndexState> for IndexCondition {
    fn eq(&self, other: &IndexState) -> bool {
        *self == other.state
    }
}

/// What one index run did. A run at a revision a base already holds answers
/// the same revisions and changes no answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexRun {
    /// The knowledge base the run indexed.
    pub knowledge: String,
    /// The kind of index the run built.
    pub kind: IndexKind,
    /// Where the base stands after the run.
    pub state: IndexState,
    /// The revision each covered folder now stands at.
    #[serde(default)]
    pub folders: Vec<FolderRev>,
}

impl IndexRun {
    /// A run that left the base fresh at `folders`.
    #[must_use]
    pub fn fresh(knowledge: &str, kind: IndexKind, folders: Vec<FolderRev>) -> IndexRun {
        IndexRun {
            knowledge: knowledge.to_owned(),
            kind,
            state: IndexState::fresh(folders.clone()),
            folders,
        }
    }

    /// Whether the run left every folder fresh.
    #[must_use]
    pub fn is_fresh(&self) -> bool {
        self.state.is_fresh()
    }
}

/// One line range a hit points at, numbered from 1 and both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Lines {
    /// The first matching line.
    pub start: usize,
    /// The last matching line.
    pub end: usize,
}

impl Lines {
    /// The range from `start` through `end`.
    #[must_use]
    pub fn new(start: usize, end: usize) -> Lines {
        Lines { start, end }
    }

    /// The first line.
    #[must_use]
    pub fn start(self) -> usize {
        self.start
    }

    /// The last line.
    #[must_use]
    pub fn end(self) -> usize {
        self.end
    }

    /// How many lines the range holds.
    #[must_use]
    pub fn count(self) -> usize {
        self.end.saturating_sub(self.start).saturating_add(1)
    }

    /// Whether `line` is in the range.
    #[must_use]
    pub fn holds(self, line: usize) -> bool {
        self.start <= line && line <= self.end
    }
}

impl From<(usize, usize)> for Lines {
    fn from((start, end): (usize, usize)) -> Lines {
        Lines { start, end }
    }
}

impl From<Lines> for (usize, usize) {
    fn from(lines: Lines) -> (usize, usize) {
        (lines.start, lines.end)
    }
}

impl From<[usize; 2]> for Lines {
    fn from([start, end]: [usize; 2]) -> Lines {
        Lines { start, end }
    }
}

impl PartialEq<(usize, usize)> for Lines {
    fn eq(&self, other: &(usize, usize)) -> bool {
        (self.start, self.end) == *other
    }
}

impl PartialEq<Lines> for (usize, usize) {
    fn eq(&self, other: &Lines) -> bool {
        *self == (other.start, other.end)
    }
}

impl PartialEq<[usize; 2]> for Lines {
    fn eq(&self, other: &[usize; 2]) -> bool {
        [self.start, self.end] == *other
    }
}

impl std::ops::Index<usize> for Lines {
    type Output = usize;

    fn index(&self, at: usize) -> &usize {
        if at == 0 { &self.start } else { &self.end }
    }
}

/// Where a hit may be checked: a folder, a path in it, the revision, and the
/// lines. A hit does not carry a file's content.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    /// The folder resource the hit is in.
    pub folder: String,
    /// The path relative to that folder's root.
    pub path: String,
    /// The revision the index was built from.
    pub rev: Rev,
    /// The lines the query matched.
    pub lines: Lines,
    /// How strongly the lines matched. Higher comes first.
    pub score: f64,
}

impl Hit {
    /// A hit that points at `folder`, `path`, lines `start` through `end`, at
    /// `folder`'s revision, with `score`.
    #[must_use]
    pub fn at(folder: &FolderRev, path: &str, start: usize, end: usize, score: f64) -> Hit {
        Hit {
            folder: folder.folder.clone(),
            path: path.to_owned(),
            rev: folder.rev.clone(),
            lines: Lines::new(start, end),
            score,
        }
    }

    /// The first matching line.
    #[must_use]
    pub fn start(&self) -> usize {
        self.lines.start
    }

    /// The last matching line.
    #[must_use]
    pub fn end(&self) -> usize {
        self.lines.end
    }

    /// The folder, path, revision, and lines as one pointer, so a reader can
    /// check the hit against the source.
    #[must_use]
    pub fn pointer(&self) -> (&str, &str, &str, Lines) {
        (&self.folder, &self.path, &self.rev, self.lines)
    }
}

/// The knowledge seam: an index per knowledge base, its state, and its
/// search. These three calls are the whole reading surface.
pub trait Knowledge {
    /// Rebuilds or refreshes `knowledge`'s index, per folder. A run at a
    /// revision the base already holds changes no answer.
    ///
    /// # Errors
    ///
    /// When a covered folder or the data folder cannot be read or written.
    fn index(&mut self, knowledge: &str) -> io::Result<IndexRun>;

    /// Where `knowledge` stands, with the revision each folder was indexed
    /// at. A stale base still answers; this call says so.
    ///
    /// # Errors
    ///
    /// When the index or a covered folder cannot be read.
    fn state(&self, knowledge: &str) -> io::Result<IndexState>;

    /// The most `most` hits in `knowledge` for `query`, each a pointer. The
    /// call never answers a file's content.
    ///
    /// # Errors
    ///
    /// When the index cannot be read.
    fn search(&self, knowledge: &str, query: &str, most: usize) -> io::Result<Vec<Hit>>;
}

/// The seam under its plural name.
pub use self::Knowledge as KnowledgeBases;
/// The seam under the name a caller asks for its index.
pub use self::Knowledge as KnowledgeIndex;
/// The seam named as a port.
pub use self::Knowledge as KnowledgePort;
