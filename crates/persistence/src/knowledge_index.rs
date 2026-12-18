// SPDX-License-Identifier: LicenseRef-Proprietary
//! The knowledge seam's adapter for SQLite: one index file per caller, a
//! lexical index in an FTS5 table, and no embedding (`specs/10-knowledge.md`,
//! `KB-*`). The port is `thread_flow_ports::knowledge::Knowledge`.
//!
//! The index is derived from the covered folders (`KB-derived`). The caller
//! gives the file's path, under the data folder and never inside a covered
//! folder (`KB-location`).

use std::fs;
use std::io;
use std::path::Path;

use rusqlite::{Connection, params};

use thread_flow_ports::knowledge::{FolderRev, Hit, IndexRun, IndexState, Knowledge};

/// The schema, made idempotently on every open.
///
/// `indexed_folders` holds, per knowledge base, each covered folder and the
/// revision it was last indexed at. `passages` is an FTS5 table of the lines
/// indexed: the base, the folder, the path relative to the folder's root, the
/// first and last line (numbered from 1, both included), and the text. Only
/// `text` is searched.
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
    text
);
";

fn other(e: rusqlite::Error) -> io::Error {
    io::Error::other(e)
}

fn not_built(call: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!("the SQLite knowledge index's {call} is not built yet"),
    )
}

/// A lexical knowledge index in one SQLite file.
///
/// No SQL text is built from a caller's values; each value goes in as a
/// parameter.
pub struct SqliteKnowledgeIndex {
    db: Connection,
}

impl SqliteKnowledgeIndex {
    /// Opens the index at `path`, creating the file and its parent folders
    /// when they are absent, and makes the schema. Opening an index that
    /// already holds the schema keeps it and what it holds.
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
        let db = Connection::open(path).map_err(other)?;
        db.execute_batch(SCHEMA).map_err(other)?;
        Ok(SqliteKnowledgeIndex { db })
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

    // K2: the index run.
    fn run_index(&mut self, knowledge: &str) -> io::Result<IndexRun> {
        let _ = (&mut self.db, knowledge);
        Err(not_built("index"))
    }

    // K3: the search.
    fn run_search(&self, knowledge: &str, query: &str, most: usize) -> io::Result<Vec<Hit>> {
        let _ = (&self.db, knowledge, query, most);
        Err(not_built("search"))
    }
}

impl Knowledge for SqliteKnowledgeIndex {
    fn index(&mut self, knowledge: &str) -> io::Result<IndexRun> {
        self.run_index(knowledge)
    }

    /// As [`Knowledge::state`]. A base that was never indexed answers
    /// `stale` with no revision (`KB-state`). A base with indexed folders
    /// answers `stale` at their revisions until the comparison with each
    /// folder's head comes with the index run.
    fn state(&self, knowledge: &str) -> io::Result<IndexState> {
        let folders = self.indexed(knowledge)?;
        Ok(IndexState::stale(folders))
    }

    fn search(&self, knowledge: &str, query: &str, most: usize) -> io::Result<Vec<Hit>> {
        self.run_search(knowledge, query, most)
    }
}
