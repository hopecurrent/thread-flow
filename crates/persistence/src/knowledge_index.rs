// SPDX-License-Identifier: LicenseRef-Proprietary
//! The knowledge seam's adapter for SQLite: one index file per caller, a
//! lexical index in an FTS5 table, and no embedding (`specs/10-knowledge.md`,
//! `KB-*`). The port is `thread_flow_ports::knowledge::Knowledge`.
//!
//! The index is derived from the covered folders (`KB-derived`). The caller
//! gives the file's path, under the data folder and never inside a covered
//! folder (`KB-location`).

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, TransactionBehavior, params};

use thread_flow_ports::knowledge::{
    FolderRev, Hit, IndexKind, IndexRun, IndexState, Knowledge, Rev,
};

use crate::knowledge_passages::passages;

/// The schema, made idempotently on every open.
///
/// `indexed_folders` holds, per knowledge base, each covered folder and the
/// revision it was last indexed at. `passages` is an FTS5 table of the lines
/// indexed: the base, the folder, the path relative to the folder's root, the
/// first and last line (numbered from 1, both included), the title (what the
/// passage is about: its headings, or the term its table row defines),
/// whether it is code (1, or 0 for prose), and the text. Only `title` and
/// `text` are searched, the title weighing [`TITLE_WEIGHT`] to the text's
/// [`TEXT_WEIGHT`].
///
/// The table reads words with `porter unicode61`: `unicode61` splits words
/// the way [`crate::knowledge_query`] does and folds case and accents, and
/// `porter` over it reduces each English word to its stem, so "rests" finds
/// "rest" and "cards" finds "card". A word that is not English, as CJK or
/// another script than Latin, is not stemmed and is found as written. A query's
/// quoted word goes through the same tokenizer, so it is stemmed too.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS indexed_folders (
    knowledge TEXT NOT NULL,
    folder    TEXT NOT NULL,
    rev       TEXT NOT NULL,
    PRIMARY KEY (knowledge, folder)
);
CREATE VIRTUAL TABLE IF NOT EXISTS passages USING fts5(
    knowledge UNINDEXED,
    folder UNINDEXED,
    path UNINDEXED,
    start_line UNINDEXED,
    end_line UNINDEXED,
    code UNINDEXED,
    title,
    text,
    tokenize = 'porter unicode61'
);
";

/// The schema's version, kept in the file's `PRAGMA user_version`. A file of
/// another version (0 for one made before the version was kept) has its
/// tables dropped and made again at open: the index is derived and rebuilt
/// by the next index run (`KB-derived`), so it opens empty and stale.
///
/// Version 4 marks code passages; version 3 stems words (`porter`);
/// version 2 matched only the form written.
pub const SCHEMA_VERSION: i64 = 4;

/// How much a word in a passage's title counts, against [`TEXT_WEIGHT`]:
/// what a passage is about weighs more than what it mentions.
pub const TITLE_WEIGHT: f64 = 5.0;

/// How much a word in a passage's text counts.
pub const TEXT_WEIGHT: f64 = 1.0;

/// What a code passage's score is multiplied by: a passage that is mostly a
/// fenced code block ranks below prose that matches as well, so a term's
/// definition comes before an example that repeats the term
/// (`crate::knowledge_passages::Passage::code`).
pub const CODE_WEIGHT: f64 = 0.5;

/// How long a connection waits for another's write to end before it answers
/// "database is locked".
pub const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Drops the index's tables when the file holds another schema version, then
/// makes the schema and records its version, in one transaction.
fn make_schema(db: &mut Connection) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    let version: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version != SCHEMA_VERSION {
        tx.execute_batch("DROP TABLE IF EXISTS passages; DROP TABLE IF EXISTS indexed_folders;")?;
    }
    tx.execute_batch(SCHEMA)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()
}

fn other(e: rusqlite::Error) -> io::Error {
    io::Error::other(e)
}

/// A lexical knowledge index in one SQLite file.
///
/// No SQL text is built from a caller's values; each value goes in as a
/// parameter.
pub struct SqliteKnowledgeIndex {
    db: Connection,
    coverage: Option<Box<dyn Coverage>>,
}

impl SqliteKnowledgeIndex {
    /// Opens the index at `path`, creating the file and its parent folders
    /// when they are absent, and makes the schema. Opening an index that
    /// already holds the schema keeps it and what it holds; one made by a
    /// build of another [`SCHEMA_VERSION`] is emptied and made again.
    ///
    /// # Errors
    ///
    /// When the folder or the file cannot be made, the file is not a
    /// database, or the schema cannot be made. An error of SQLite's own comes
    /// back as an error of kind [`io::ErrorKind::Other`].
    pub fn open(path: &Path) -> io::Result<SqliteKnowledgeIndex> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let mut db = Connection::open(path).map_err(other)?;
        // Two connections can meet on one file: a server opened again on its
        // data folder while the last one's index run still writes. A
        // transaction that reads first and then writes cannot wait for the
        // other's write: SQLite answers SQLITE_BUSY at once, the busy handler
        // not called, as `sqlite3_busy_handler` says of a lock it could only
        // get by deadlock ("database is locked"). `BEGIN IMMEDIATE` takes the
        // write lock first, where the busy timeout waits (SQLite's page on
        // transactions, "Read transactions versus write transactions").
        db.busy_timeout(BUSY_TIMEOUT).map_err(other)?;
        db.set_transaction_behavior(TransactionBehavior::Immediate);
        make_schema(&mut db).map_err(other)?;
        Ok(SqliteKnowledgeIndex { db, coverage: None })
    }

    /// The folders `knowledge` was indexed at, by folder.
    fn indexed(&self, knowledge: &str) -> io::Result<Vec<FolderRev>> {
        let mut query = self
            .db
            .prepare("SELECT folder, rev FROM indexed_folders WHERE knowledge = ?1 ORDER BY folder")
            .map_err(other)?;
        let rows = query
            .query_map(params![knowledge], |row| {
                Ok(FolderRev {
                    folder: row.get(0)?,
                    rev: row.get(1)?,
                })
            })
            .map_err(other)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(other)
    }

    /// How many passages the index holds for `knowledge`, over all its
    /// folders.
    ///
    /// # Errors
    ///
    /// When SQLite refuses the count, as an error of kind
    /// [`io::ErrorKind::Other`].
    pub fn passages(&self, knowledge: &str) -> io::Result<u64> {
        let count: i64 = self
            .db
            .query_row(
                "SELECT count(*) FROM passages WHERE knowledge = ?1",
                params![knowledge],
                |row| row.get(0),
            )
            .map_err(other)?;
        u64::try_from(count).map_err(io::Error::other)
    }

    // K2: the index run.
    fn run_index(&mut self, knowledge: &str) -> io::Result<IndexRun> {
        let Some(coverage) = self.coverage.as_ref() else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "the SQLite knowledge index has no coverage, so an index run of {knowledge:?} \
                     is not built yet; hand it one with `with_coverage`"
                ),
            ));
        };
        let mut covered = coverage.covered(knowledge)?;
        covered.sort_by(|a, b| a.folder.cmp(&b.folder));
        let held = self.indexed(knowledge)?;
        for gone in held
            .iter()
            .filter(|was| !covered.iter().any(|one| one.folder == was.folder))
        {
            forget_folder(&mut self.db, knowledge, &gone.folder)?;
        }
        for one in &covered {
            let current = held
                .iter()
                .any(|was| was.folder == one.folder && was.rev == one.rev);
            if !current {
                index_folder(&mut self.db, knowledge, one)?;
            }
        }
        let folders = covered
            .into_iter()
            .map(|one| FolderRev {
                folder: one.folder,
                rev: one.rev,
            })
            .collect();
        Ok(IndexRun::fresh(knowledge, IndexKind::Lexical, folders))
    }

    // K3: the search.
    /// The best `most` passages of `knowledge` for `query` (`KB-calls`),
    /// each a pointer at its folder's indexed revision (`KB-hit`,
    /// `KB-stale`).
    ///
    /// The score is FTS5's `bm25` negated, with the title weighing
    /// [`TITLE_WEIGHT`] and the text [`TEXT_WEIGHT`]: `bm25` is lower-is-better and
    /// below zero for a match, so its negation is above zero and higher
    /// comes first, as a [`Hit`]'s score reads. Equal scores fall back to
    /// the path, then the first line, then the folder, so one index answers
    /// one order. A code passage's score is multiplied by [`CODE_WEIGHT`].
    /// A query with no word asks nothing and answers no hit.
    ///
    /// Before the score, a passage whose whole title is the query's words
    /// ([`crate::knowledge_query::exact_title`]) comes before every passage
    /// whose title only holds them (`KB-term-first`): "what is a card" finds
    /// the glossary's `card` row before a guide's `New card` row. Without it,
    /// a word as common as "card" has so little weight that a short row
    /// naming it twice outscores the row that defines it.
    fn run_search(&self, knowledge: &str, query: &str, most: usize) -> io::Result<Vec<Hit>> {
        let (Some(expression), Some(title)) = (
            crate::knowledge_query::match_expression(query),
            crate::knowledge_query::exact_title(query),
        ) else {
            return Ok(Vec::new());
        };
        if most == 0 {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(most).unwrap_or(i64::MAX);
        // `bm25` takes one weight per column in order, the unindexed ones
        // included: knowledge, folder, path, start_line, end_line, code, title,
        // text. `rank` is below zero, so a weight under 1 brings it nearer zero.
        let mut statement = self
            .db
            .prepare(
                "SELECT p.folder, f.rev, p.path, p.start_line, p.end_line,
                        bm25(passages, 0, 0, 0, 0, 0, 0, ?4, ?5)
                          * CASE WHEN p.code = 1 THEN ?6 ELSE 1.0 END AS rank
                 FROM passages AS p
                 JOIN indexed_folders AS f
                   ON f.knowledge = p.knowledge AND f.folder = p.folder
                 WHERE passages MATCH ?1 AND p.knowledge = ?2
                 ORDER BY lower(p.title) = ?7 DESC, rank, p.path, p.start_line, p.folder
                 LIMIT ?3",
            )
            .map_err(other)?;
        let rows = statement
            .query_map(
                params![
                    expression,
                    knowledge,
                    limit,
                    TITLE_WEIGHT,
                    TEXT_WEIGHT,
                    CODE_WEIGHT,
                    title
                ],
                |row| {
                    let folder = FolderRev {
                        folder: row.get(0)?,
                        rev: row.get(1)?,
                    };
                    let path: String = row.get(2)?;
                    let start: i64 = row.get(3)?;
                    let end: i64 = row.get(4)?;
                    let rank: f64 = row.get(5)?;
                    Ok((folder, path, start, end, rank))
                },
            )
            .map_err(other)?;
        let mut hits = Vec::new();
        for row in rows {
            let (folder, path, start, end, rank) = row.map_err(other)?;
            hits.push(Hit::at(
                &folder,
                &path,
                line_number(start)?,
                line_number(end)?,
                -rank,
            ));
        }
        Ok(hits)
    }
}

/// A stored line number as a line, refused when it is below 1.
fn line_number(stored: i64) -> io::Result<usize> {
    usize::try_from(stored)
        .ok()
        .filter(|line| *line >= 1)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the knowledge index holds the line number {stored}, below 1"),
            )
        })
}

impl Knowledge for SqliteKnowledgeIndex {
    fn index(&mut self, knowledge: &str) -> io::Result<IndexRun> {
        self.run_index(knowledge)
    }

    /// As [`Knowledge::state`], computed from the coverage (`KB-state`): a
    /// base is `fresh` when the folders recorded are exactly the folders
    /// covered, each at its current revision, and `stale` otherwise. Either
    /// way the folders listed are those indexed, at the revision indexed; a
    /// folder never indexed has none to list. A base never indexed, or one
    /// the coverage answers no folder for, is `stale`, and so is every base
    /// when the index has no coverage to compare with. An error of the
    /// coverage's comes back as it is.
    fn state(&self, knowledge: &str) -> io::Result<IndexState> {
        let held = self.indexed(knowledge)?;
        let Some(coverage) = self.coverage.as_ref() else {
            return Ok(IndexState::stale(held));
        };
        let covered = coverage.covered(knowledge)?;
        Ok(if is_current(&held, &covered) {
            IndexState::fresh(held)
        } else {
            IndexState::stale(held)
        })
    }

    fn search(&self, knowledge: &str, query: &str, most: usize) -> io::Result<Vec<Hit>> {
        self.run_search(knowledge, query, most)
    }
}

/// Whether `held` records every folder of `covered` at its current revision
/// and no other folder (`KB-state`). Nothing indexed is never current.
fn is_current(held: &[FolderRev], covered: &[CoveredFolder]) -> bool {
    !held.is_empty()
        && covered.iter().all(|one| {
            held.iter()
                .any(|was| was.folder == one.folder && was.rev == one.rev)
        })
        && held
            .iter()
            .all(|was| covered.iter().any(|one| one.folder == was.folder))
}

/// A file larger than this many bytes is left out of the index: it is
/// unlikely to be prose a person wrote, and it would crowd every answer.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// How many bytes from a file's start are read for a NUL byte; a file with
/// one there is binary and is left out (`KB-ignore`). A file that is not
/// UTF-8 is left out as well.
pub const BINARY_PROBE_BYTES: usize = 8000;

/// Folders the tree ignores wherever they are (`KB-ignore`).
pub const IGNORED_FOLDERS: &[&str] = &[".git", "node_modules"];

/// File names the index always leaves out, whatever a base's denial list
/// holds (`KB-deny`).
pub const ALWAYS_DENIED_NAMES: &[&str] = &[".env"];

/// File extensions the index always leaves out: keys (`KB-deny`).
pub const ALWAYS_DENIED_EXTENSIONS: &[&str] = &["pem", "key"];

/// One folder a knowledge base covers, as the index run reads it: its
/// resource id, its root on this device, and the revision it stands on now
/// (its git head, or the digest of a document set's file tree).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoveredFolder {
    /// The folder resource's id.
    pub folder: String,
    /// The folder's root on this device.
    pub root: PathBuf,
    /// The revision the folder stands on now.
    pub rev: Rev,
}

/// Where the index learns a base's covered folders and their current
/// revisions. The knowledge base and the folder resources are the
/// service's to read; the index only reads the files. A coverage moves with
/// its index, so it may go to another thread.
pub trait Coverage: Send {
    /// The folders `knowledge` covers, each at its current revision.
    ///
    /// # Errors
    ///
    /// When the base or one of its folders cannot be read.
    fn covered(&self, knowledge: &str) -> io::Result<Vec<CoveredFolder>>;
}

impl<F> Coverage for F
where
    F: Fn(&str) -> io::Result<Vec<CoveredFolder>> + Send,
{
    fn covered(&self, knowledge: &str) -> io::Result<Vec<CoveredFolder>> {
        self(knowledge)
    }
}

impl SqliteKnowledgeIndex {
    /// The index, reading each base's folders from `coverage` on an index
    /// run. Without one, an index run answers [`io::ErrorKind::Unsupported`].
    #[must_use]
    pub fn with_coverage(mut self, coverage: impl Coverage + 'static) -> SqliteKnowledgeIndex {
        self.coverage = Some(Box::new(coverage));
        self
    }
}

/// Drops a folder the base no longer covers: its passages and its revision,
/// in one transaction.
fn forget_folder(db: &mut Connection, knowledge: &str, folder: &str) -> io::Result<()> {
    let tx = db.transaction().map_err(other)?;
    tx.execute(
        "DELETE FROM passages WHERE knowledge = ?1 AND folder = ?2",
        params![knowledge, folder],
    )
    .map_err(other)?;
    tx.execute(
        "DELETE FROM indexed_folders WHERE knowledge = ?1 AND folder = ?2",
        params![knowledge, folder],
    )
    .map_err(other)?;
    tx.commit().map_err(other)
}

/// Rebuilds one folder's passages at its current revision, in one
/// transaction (`KB-rebuild`): a failure leaves the previous passages and
/// revision as they were.
fn index_folder(db: &mut Connection, knowledge: &str, one: &CoveredFolder) -> io::Result<()> {
    let mut files = Vec::new();
    walk(&one.root, "", &mut files)?;
    let tx = db.transaction().map_err(other)?;
    tx.execute(
        "DELETE FROM passages WHERE knowledge = ?1 AND folder = ?2",
        params![knowledge, one.folder],
    )
    .map_err(other)?;
    {
        let mut insert = tx
            .prepare(
                "INSERT INTO passages \
                 (knowledge, folder, path, start_line, end_line, code, title, text) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )
            .map_err(other)?;
        for (relative, path) in &files {
            let Some(content) = text_of(path)? else {
                continue;
            };
            let extension = path.extension().and_then(OsStr::to_str).unwrap_or("");
            for passage in passages(&content, extension) {
                let start = i64::try_from(passage.lines.start).map_err(io::Error::other)?;
                let end = i64::try_from(passage.lines.end).map_err(io::Error::other)?;
                insert
                    .execute(params![
                        knowledge,
                        one.folder,
                        relative,
                        start,
                        end,
                        i64::from(passage.code),
                        passage.title,
                        passage.text,
                    ])
                    .map_err(other)?;
            }
        }
    }
    tx.execute(
        "INSERT INTO indexed_folders (knowledge, folder, rev) VALUES (?1, ?2, ?3) \
         ON CONFLICT (knowledge, folder) DO UPDATE SET rev = excluded.rev",
        params![knowledge, one.folder, one.rev],
    )
    .map_err(other)?;
    tx.commit().map_err(other)
}

/// Collects the files under `dir`, each as its path relative to the folder's
/// root (with `/` between parts) and its path on this device, in name order.
/// A link is not followed; an ignored folder and an always-denied file are
/// left out.
fn walk(dir: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let relative = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if !IGNORED_FOLDERS.contains(&name) {
                walk(&entry.path(), &relative, files)?;
            }
        } else if kind.is_file() && !always_denied(name) {
            files.push((relative, entry.path()));
        }
    }
    Ok(())
}

fn always_denied(name: &str) -> bool {
    let extension = Path::new(name).extension().and_then(OsStr::to_str);
    ALWAYS_DENIED_NAMES.contains(&name)
        || extension.is_some_and(|ext| {
            ALWAYS_DENIED_EXTENSIONS
                .iter()
                .any(|denied| ext.eq_ignore_ascii_case(denied))
        })
}

/// A file's text, or nothing for a file too large, binary, or not UTF-8.
fn text_of(path: &Path) -> io::Result<Option<String>> {
    if fs::metadata(path)?.len() > MAX_FILE_BYTES {
        return Ok(None);
    }
    let bytes = fs::read(path)?;
    let probe = bytes.get(..BINARY_PROBE_BYTES).unwrap_or(&bytes);
    if probe.contains(&0) {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}
