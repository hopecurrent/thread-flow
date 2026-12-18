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
//! The knowledge index's run in SQLite (`src/knowledge_index.rs`): per
//! folder, at a revision (`specs/10-knowledge.md`, section 2.2).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use thread_flow_persistence::knowledge_index::{CoveredFolder, SqliteKnowledgeIndex};
use thread_flow_ports::knowledge::{FolderRev, IndexKind, Knowledge};

/// A folder no other test uses; it is removed when this drops.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let p =
            std::env::temp_dir().join(format!("gt_knowledge_run_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("make the folder");
        TempDir(p)
    }

    fn index(&self) -> PathBuf {
        self.0.join("data").join("knowledge").join("index.db")
    }

    /// Writes `content` at `path` under the covered folder `folder`.
    fn write(&self, folder: &str, path: &str, content: &[u8]) {
        let file = self.root(folder).join(path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).expect("make the parent");
        }
        fs::write(file, content).expect("write the file");
    }

    fn root(&self, folder: &str) -> PathBuf {
        self.0.join("folders").join(folder)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The base's folders and their revisions, which a test moves by hand.
type Revs = Arc<Mutex<Vec<(String, String)>>>;

fn open(dir: &TempDir, revs: &Revs) -> SqliteKnowledgeIndex {
    let root = dir.0.join("folders");
    let revs = Arc::clone(revs);
    SqliteKnowledgeIndex::open(&dir.index())
        .expect("open the index")
        .with_coverage(move |_: &str| -> io::Result<Vec<CoveredFolder>> {
            Ok(revs
                .lock()
                .expect("the revisions")
                .iter()
                .map(|(folder, rev)| CoveredFolder {
                    folder: folder.clone(),
                    root: root.join(folder),
                    rev: rev.clone(),
                })
                .collect())
        })
}

fn revs(pairs: &[(&str, &str)]) -> Revs {
    Arc::new(Mutex::new(
        pairs
            .iter()
            .map(|(f, r)| ((*f).to_owned(), (*r).to_owned()))
            .collect(),
    ))
}

/// Every passage row: folder, path, first line, last line, text, sorted.
fn rows(path: &Path) -> Vec<(String, String, i64, i64, String)> {
    let db = Connection::open(path).expect("open the file");
    let mut query = db
        .prepare(
            "SELECT folder, path, start_line, end_line, text FROM passages \
             ORDER BY folder, path, start_line",
        )
        .expect("prepare");
    query
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .expect("query")
        .collect::<Result<Vec<_>, _>>()
        .expect("read the rows")
}

fn at(folder: &str, rev: &str) -> FolderRev {
    FolderRev {
        folder: folder.to_owned(),
        rev: rev.to_owned(),
    }
}

/// `KB-rebuild`: a run at a revision the base already holds changes no
/// answer, even when the files moved under it, and the run answers the
/// revisions it stands on.
#[test]
fn kb_rebuild_indexing_twice_at_one_revision_changes_nothing() {
    let dir = TempDir::new("twice");
    dir.write("notes", "a.md", b"# One\n\nfirst words\n");
    let revs = revs(&[("notes", "r1")]);
    let mut index = open(&dir, &revs);
    let run = index.index("kb").expect("index once");
    assert!(run.is_fresh());
    assert_eq!(run.kind, IndexKind::Lexical);
    assert_eq!(run.folders, vec![at("notes", "r1")]);
    let first = rows(&dir.index());
    assert!(!first.is_empty());
    dir.write("notes", "a.md", b"# Changed\n\nwithout a new revision\n");
    let again = index.index("kb").expect("index twice");
    assert_eq!(again, run);
    assert_eq!(rows(&dir.index()), first);
}

/// `KB-rebuild`, `KB-derived`: at a new revision a changed file's old
/// passages are gone and its new ones are there.
#[test]
fn kb_rebuild_a_changed_files_old_passages_are_gone() {
    let dir = TempDir::new("changed");
    dir.write("notes", "a.txt", b"old words\n");
    let revs = revs(&[("notes", "r1")]);
    let mut index = open(&dir, &revs);
    index.index("kb").expect("index once");
    dir.write("notes", "a.txt", b"new words\n");
    revs.lock().expect("the revisions")[0].1 = "r2".to_owned();
    let run = index.index("kb").expect("index at r2");
    assert_eq!(run.folders, vec![at("notes", "r2")]);
    let texts: Vec<String> = rows(&dir.index()).into_iter().map(|r| r.4).collect();
    assert_eq!(texts, vec!["new words\n".to_owned()]);
    assert_eq!(
        index.state("kb").expect("state").rev_of("notes"),
        Some(&"r2".to_owned())
    );
}

/// `KB-rebuild`: the write is per folder; moving one folder leaves the
/// other's passages and revision as they were.
#[test]
fn kb_rebuild_two_folders_are_independent() {
    let dir = TempDir::new("two");
    dir.write("code", "lib.rs", b"fn one() {}\n");
    dir.write("docs", "guide.md", b"# Guide\n\nread me\n");
    let revs = revs(&[("code", "c1"), ("docs", "d1")]);
    let mut index = open(&dir, &revs);
    index.index("kb").expect("index once");
    let docs_before: Vec<_> = rows(&dir.index())
        .into_iter()
        .filter(|r| r.0 == "docs")
        .collect();
    dir.write("code", "lib.rs", b"fn two() {}\n");
    dir.write(
        "docs",
        "guide.md",
        b"# Moved\n\nbut not at a new revision\n",
    );
    revs.lock().expect("the revisions")[0].1 = "c2".to_owned();
    let run = index.index("kb").expect("index again");
    assert_eq!(run.folders, vec![at("code", "c2"), at("docs", "d1")]);
    let after = rows(&dir.index());
    let docs_after: Vec<_> = after.iter().filter(|r| r.0 == "docs").cloned().collect();
    assert_eq!(docs_after, docs_before);
    let code: Vec<_> = after
        .iter()
        .filter(|r| r.0 == "code")
        .map(|r| r.4.clone())
        .collect();
    assert_eq!(code, vec!["fn two() {}\n".to_owned()]);
}

/// `KB-ignore`: a binary file is left out, and so is what the tree ignores.
#[test]
fn kb_ignore_a_binary_file_is_skipped() {
    let dir = TempDir::new("binary");
    dir.write("notes", "a.txt", b"plain text\n");
    dir.write("notes", "image.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
    dir.write("notes", ".git/HEAD", b"ref: refs/heads/main\n");
    dir.write("notes", "node_modules/x/index.js", b"module.exports = 1;\n");
    let revs = revs(&[("notes", "r1")]);
    let mut index = open(&dir, &revs);
    index.index("kb").expect("index");
    let paths: Vec<String> = rows(&dir.index()).into_iter().map(|r| r.1).collect();
    assert_eq!(paths, vec!["a.txt".to_owned()]);
}

/// `KB-resolve`: each row's line range holds exactly the file's lines it
/// names, and the rows of a file cover it in order.
#[test]
fn kb_resolve_line_ranges_in_the_table_match_the_file() {
    let dir = TempDir::new("lines");
    let mut content = String::from("# Title\n\nopening words\n\n## Part\n\n");
    for n in 0..40 {
        content.push_str(&format!("line {n} of a long part that will be cut\n"));
    }
    dir.write("notes", "sub/doc.md", content.as_bytes());
    let revs = revs(&[("notes", "r1")]);
    let mut index = open(&dir, &revs);
    index.index("kb").expect("index");
    let file: Vec<&str> = content.split_inclusive('\n').collect();
    let rows = rows(&dir.index());
    assert!(rows.len() > 1);
    let mut next = 1;
    for (_, path, start, end, text) in rows {
        assert_eq!(path, "sub/doc.md");
        assert_eq!(start, next);
        let first = usize::try_from(start - 1).expect("a line");
        let last = usize::try_from(end).expect("a line");
        assert_eq!(text, file[first..last].concat());
        next = end + 1;
    }
    assert_eq!(usize::try_from(next - 1).expect("a line"), file.len());
}
