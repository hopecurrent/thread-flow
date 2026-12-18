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
    /// The best `most` passages of `knowledge` for `query` (`KB-calls`),
    /// each a pointer at its folder's indexed revision (`KB-hit`,
    /// `KB-stale`).
    ///
    /// The score is FTS5's `bm25` negated: `bm25` is lower-is-better and
    /// below zero for a match, so its negation is above zero and higher
    /// comes first, as a [`Hit`]'s score reads. Equal scores fall back to
    /// the path, then the first line, then the folder, so one index answers
    /// one order. A query with no word asks nothing and answers no hit.
    fn run_search(&self, knowledge: &str, query: &str, most: usize) -> io::Result<Vec<Hit>> {
        let Some(expression) = crate::knowledge_query::match_expression(query) else {
            return Ok(Vec::new());
        };
        if most == 0 {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(most).unwrap_or(i64::MAX);
        let mut statement = self
            .db
            .prepare(
                "SELECT p.folder, f.rev, p.path, p.start_line, p.end_line, bm25(passages)
                 FROM passages AS p
                 JOIN indexed_folders AS f
                   ON f.knowledge = p.knowledge AND f.folder = p.folder
                 WHERE passages MATCH ?1 AND p.knowledge = ?2
                 ORDER BY bm25(passages), p.path, p.start_line, p.folder
                 LIMIT ?3",
            )
            .map_err(other)?;
        let rows = statement
            .query_map(params![expression, knowledge, limit], |row| {
                let folder = FolderRev {
                    folder: row.get(0)?,
                    rev: row.get(1)?,
                };
                let path: String = row.get(2)?;
                let start: i64 = row.get(3)?;
                let end: i64 = row.get(4)?;
                let rank: f64 = row.get(5)?;
                Ok((folder, path, start, end, rank))
            })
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
