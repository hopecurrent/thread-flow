// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]
//! The knowledge index in SQLite (`src/knowledge_index.rs`): the file, the
//! schema, and the state of a base never indexed (`specs/10-knowledge.md`).

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use rusqlite::Connection;
use thread_flow_persistence::knowledge_index::SqliteKnowledgeIndex;
use thread_flow_ports::knowledge::{IndexCondition, Knowledge};

/// A folder no other test uses; it is removed when this drops.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let p = std::env::temp_dir().join(format!("gt_knowledge_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        TempDir(p)
    }

    fn file(&self) -> PathBuf {
        self.0.join("knowledge").join("index.db")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The names of the tables the file holds, sorted.
fn tables(path: &PathBuf) -> Vec<String> {
    let db = Connection::open(path).expect("open the file");
    let mut query = db
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .expect("prepare");
    query
        .query_map([], |row| row.get::<_, String>(0))
        .expect("query")
        .collect::<Result<Vec<_>, _>>()
        .expect("read the names")
}

/// `KB-location`: the file is made where the caller asked, with the folders
/// above it, and nowhere else.
#[test]
fn the_file_is_created_where_asked() {
    let dir = TempDir::new("where");
    let path = dir.file();
    assert!(!path.exists());
    let _index = SqliteKnowledgeIndex::open(&path).expect("open the index");
    assert!(path.is_file());
    let made: Vec<_> = fs::read_dir(dir.0.join("knowledge"))
        .expect("read the folder")
        .map(|one| one.expect("an entry").file_name())
        .collect();
    assert_eq!(made, vec![std::ffi::OsString::from("index.db")]);
}

/// `KB-derived`, `KB-index-kind`: the schema is the folders' revisions and an
/// FTS5 table of passages, and a second open keeps it and its rows.
#[test]
fn opening_twice_keeps_the_schema() {
    let dir = TempDir::new("twice");
    let path = dir.file();
    drop(SqliteKnowledgeIndex::open(&path).expect("open once"));
    let first = tables(&path);
    assert!(first.contains(&"indexed_folders".to_owned()));
    assert!(first.contains(&"passages".to_owned()));
    {
        let db = Connection::open(&path).expect("open the file");
        db.execute(
            "INSERT INTO indexed_folders (knowledge, folder, rev) VALUES ('kb', 'notes', 'abc')",
            [],
        )
        .expect("insert a folder");
        db.execute(
            "INSERT INTO passages (knowledge, folder, path, start_line, end_line, text) \
             VALUES ('kb', 'notes', 'a.md', 1, 2, 'hello world')",
            [],
        )
        .expect("insert a passage");
    }
    let index = SqliteKnowledgeIndex::open(&path).expect("open twice");
    assert_eq!(tables(&path), first);
    let state = index.state("kb").expect("state");
    assert_eq!(state.rev_of("notes"), Some(&"abc".to_owned()));
    let db = Connection::open(&path).expect("open the file");
    let found: i64 = db
        .query_row(
            "SELECT count(*) FROM passages WHERE passages MATCH 'hello'",
            [],
            |row| row.get(0),
        )
        .expect("match");
    assert_eq!(found, 1);
}

/// An open while another connection writes to the file waits for that write
/// to end, and does not answer "database is locked" at once: a server opened
/// again on its data folder while the last one's index run still writes.
#[test]
fn an_open_waits_for_another_connections_write() {
    let dir = TempDir::new("busy");
    let path = dir.file();
    drop(SqliteKnowledgeIndex::open(&path).expect("open once"));
    let (writing, written) = std::sync::mpsc::channel();
    let held = path.clone();
    let writer = std::thread::spawn(move || {
        let db = Connection::open(&held).expect("open the file");
        db.execute_batch(
            "BEGIN IMMEDIATE;
             INSERT INTO indexed_folders (knowledge, folder, rev) VALUES ('kb', 'notes', 'abc');",
        )
        .expect("start a write");
        writing.send(()).expect("say the write started");
        std::thread::sleep(std::time::Duration::from_millis(400));
        db.execute_batch("COMMIT").expect("end the write");
    });
    written.recv().expect("the write started");
    let index = SqliteKnowledgeIndex::open(&path).expect("the open waits for the write");
    writer.join().expect("the writer ends");
    let state = index.state("kb").expect("state");
    assert_eq!(state.rev_of("notes"), Some(&"abc".to_owned()));
}

/// `KB-state`: a base never indexed answers `stale` with no revision.
#[test]
fn an_unknown_base_is_stale_with_no_revision() {
    let dir = TempDir::new("unknown");
    let index = SqliteKnowledgeIndex::open(&dir.file()).expect("open the index");
    let state = index.state("never-indexed").expect("state");
    assert_eq!(state.state, IndexCondition::Stale);
    assert!(state.folders.is_empty());
    assert_eq!(state.reason, None);
}

/// `KB-calls`: the index run says plainly it is not built; the search is
/// tested in `knowledge_search.rs`.
#[test]
fn index_and_search_are_not_built_yet() {
    let dir = TempDir::new("unbuilt");
    let mut index = SqliteKnowledgeIndex::open(&dir.file()).expect("open the index");
    let ran = index.index("kb").expect_err("index is not built");
    assert_eq!(ran.kind(), ErrorKind::Unsupported);
    assert!(ran.to_string().contains("not built yet"));
}

/// `KB-derived`: a file made by a build before the title column is emptied
/// and made again at open, not refused: it answers stale with no folder and
/// no hit, and takes passages with a title.
#[test]
fn an_index_of_an_older_shape_opens_empty_and_stale() {
    let dir = TempDir::new("older");
    let path = dir.file();
    fs::create_dir_all(path.parent().expect("a parent")).expect("make the folder");
    {
        let db = Connection::open(&path).expect("open the file");
        db.execute_batch(
            "CREATE TABLE indexed_folders (knowledge TEXT NOT NULL, folder TEXT NOT NULL, \
             rev TEXT NOT NULL, PRIMARY KEY (knowledge, folder));
             CREATE VIRTUAL TABLE passages USING fts5(knowledge UNINDEXED, folder UNINDEXED, \
             path UNINDEXED, start_line UNINDEXED, end_line UNINDEXED, text);
             INSERT INTO indexed_folders VALUES ('kb', 'notes', 'abc');
             INSERT INTO passages VALUES ('kb', 'notes', 'a.md', 1, 2, 'hello world');",
        )
        .expect("make the older shape");
    }

    let index = SqliteKnowledgeIndex::open(&path).expect("open the older file");

    let state = index.state("kb").expect("state");
    assert_eq!(state.state, IndexCondition::Stale);
    assert!(state.folders.is_empty());
    assert!(index.search("kb", "hello", 10).expect("search").is_empty());
    let db = Connection::open(&path).expect("open the file");
    let left: i64 = db
        .query_row("SELECT count(*) FROM passages", [], |row| row.get(0))
        .expect("count");
    assert_eq!(left, 0, "the older passages are gone");
    db.execute(
        "INSERT INTO passages (knowledge, folder, path, start_line, end_line, title, text) \
         VALUES ('kb', 'notes', 'a.md', 1, 2, 'Greeting', 'hello world')",
        [],
    )
    .expect("the title column is there");
    drop(index);
    drop(SqliteKnowledgeIndex::open(&path).expect("open again"));
    let kept: i64 = db
        .query_row("SELECT count(*) FROM passages", [], |row| row.get(0))
        .expect("count");
    assert_eq!(kept, 1, "a file of the current shape keeps its rows");
}
