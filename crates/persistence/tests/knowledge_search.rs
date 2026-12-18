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
//! The knowledge index's search in SQLite (`src/knowledge_index.rs`,
//! `specs/10-knowledge.md` section 2.3). The rows go in with SQL: indexing
//! is another part's work.

use std::fs;
use std::path::PathBuf;

use rusqlite::{Connection, params};
use thread_flow_persistence::knowledge_index::{CODE_WEIGHT, SqliteKnowledgeIndex};
use thread_flow_ports::knowledge::{Hit, Knowledge};

/// An index in a folder of its own, with the file's path beside it so the
/// test can write rows into it; the folder goes when this drops.
struct Scratch {
    root: PathBuf,
    db: PathBuf,
    index: SqliteKnowledgeIndex,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A fresh index named for one test.
fn scratch(name: &str) -> Scratch {
    let root =
        std::env::temp_dir().join(format!("gt_knowledge_search_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let db = root.join("index.db");
    let index = SqliteKnowledgeIndex::open(&db).expect("open the index");
    Scratch { root, db, index }
}

/// Records `folder` of `knowledge` as indexed at `rev`.
fn folder(dir: &Scratch, knowledge: &str, folder: &str, rev: &str) {
    let db = Connection::open(&dir.db).expect("open the file");
    db.execute(
        "INSERT INTO indexed_folders (knowledge, folder, rev) VALUES (?1, ?2, ?3)",
        params![knowledge, folder, rev],
    )
    .expect("insert the folder");
}

/// Adds one passage of `knowledge`.
fn passage(
    dir: &Scratch,
    knowledge: &str,
    folder: &str,
    path: &str,
    lines: (i64, i64),
    text: &str,
) {
    let db = Connection::open(&dir.db).expect("open the file");
    db.execute(
        "INSERT INTO passages (knowledge, folder, path, start_line, end_line, text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![knowledge, folder, path, lines.0, lines.1, text],
    )
    .expect("insert the passage");
}

/// The path and first line of each hit, in order.
fn places(hits: &[Hit]) -> Vec<(String, usize)> {
    hits.iter()
        .map(|hit| (hit.path.clone(), hit.start()))
        .collect()
}

/// `KB-calls`, `KB-hit`: a query finds the passage holding its words, and
/// the hit is a pointer at its lines.
#[test]
fn a_query_finds_the_passage_holding_its_words() {
    let dir = scratch("finds");
    let knowledge = &dir.index;
    folder(&dir, "docs", "guide", "r1");
    passage(
        &dir,
        "docs",
        "guide",
        "a.md",
        (1, 4),
        "the weaver threads the loom",
    );
    passage(
        &dir,
        "docs",
        "guide",
        "b.md",
        (10, 12),
        "a recipe for bread",
    );

    let hits = knowledge.search("docs", "loom", 10).expect("search");

    assert_eq!(places(&hits), vec![("a.md".to_owned(), 1)]);
    let hit = hits.first().expect("one hit");
    assert_eq!(hit.folder, "guide");
    assert_eq!(hit.lines, (1, 4));
    assert!(
        hit.score > 0.0,
        "a hit's score is above zero: {}",
        hit.score
    );
}

/// `KB-calls`: best score first; a passage holding more of the words ranks
/// higher.
#[test]
fn more_matching_words_rank_higher() {
    let dir = scratch("rank");
    let knowledge = &dir.index;
    folder(&dir, "docs", "guide", "r1");
    passage(
        &dir,
        "docs",
        "guide",
        "one.md",
        (1, 1),
        "loom and some other words here",
    );
    passage(
        &dir,
        "docs",
        "guide",
        "two.md",
        (1, 1),
        "loom and shuttle and other words",
    );
    passage(
        &dir,
        "docs",
        "guide",
        "none.md",
        (1, 1),
        "nothing of the kind is here",
    );

    let hits = knowledge
        .search("docs", "loom shuttle", 10)
        .expect("search");

    assert_eq!(
        places(&hits),
        vec![("two.md".to_owned(), 1), ("one.md".to_owned(), 1)]
    );
    let scores: Vec<f64> = hits.iter().map(|hit| hit.score).collect();
    assert!(scores[0] > scores[1], "higher comes first: {scores:?}");
}

/// `KB-calls`: at most `most` hits, the best ones.
#[test]
fn most_is_kept() {
    let dir = scratch("most");
    let knowledge = &dir.index;
    folder(&dir, "docs", "guide", "r1");
    for at in 1..=5 {
        passage(&dir, "docs", "guide", "a.md", (at, at), "loom");
    }

    assert_eq!(
        knowledge.search("docs", "loom", 3).expect("search").len(),
        3
    );
    assert!(
        knowledge
            .search("docs", "loom", 0)
            .expect("search")
            .is_empty()
    );
}

/// `KB-calls`, `KB-index-kind`: equal scores fall back to the path, then the
/// first line, so the order is the same on every call.
#[test]
fn ties_are_stable() {
    let dir = scratch("ties");
    let knowledge = &dir.index;
    folder(&dir, "docs", "guide", "r1");
    passage(&dir, "docs", "guide", "b.md", (7, 7), "loom");
    passage(&dir, "docs", "guide", "a.md", (9, 9), "loom");
    passage(&dir, "docs", "guide", "b.md", (2, 2), "loom");
    passage(&dir, "docs", "guide", "a.md", (3, 3), "loom");

    let first = knowledge.search("docs", "loom", 10).expect("search");
    let again = knowledge.search("docs", "loom", 10).expect("search");

    assert_eq!(
        places(&first),
        vec![
            ("a.md".to_owned(), 3),
            ("a.md".to_owned(), 9),
            ("b.md".to_owned(), 2),
            ("b.md".to_owned(), 7),
        ]
    );
    assert_eq!(first, again);
}

/// A query of only punctuation holds no word: no hit, and no error from
/// FTS5's syntax.
#[test]
fn a_query_of_punctuation_gives_no_hits() {
    let dir = scratch("punctuation");
    let knowledge = &dir.index;
    folder(&dir, "docs", "guide", "r1");
    passage(&dir, "docs", "guide", "a.md", (1, 1), "loom");

    for query in ["", "   ", "\"*:^-+(){}", "AND OR NOT", "?!.,;"] {
        let hits = knowledge.search("docs", query, 10).expect("no error");
        assert!(hits.is_empty(), "{query:?} gives no hit");
    }
}

/// `KB-state`: a base with nothing indexed answers no hit, and another
/// base's passages are not its own.
#[test]
fn a_base_with_nothing_indexed_gives_no_hits() {
    let dir = scratch("empty");
    let knowledge = &dir.index;
    assert!(
        knowledge
            .search("docs", "loom", 10)
            .expect("search")
            .is_empty()
    );

    folder(&dir, "other", "guide", "r1");
    passage(&dir, "other", "guide", "a.md", (1, 1), "loom");
    assert!(
        knowledge
            .search("docs", "loom", 10)
            .expect("search")
            .is_empty()
    );
}

/// `KB-hit`, `KB-stale`: each hit names the revision its folder was indexed
/// at.
#[test]
fn hits_carry_the_folders_revision() {
    let dir = scratch("rev");
    let knowledge = &dir.index;
    folder(&dir, "docs", "code", "c0ffee");
    folder(&dir, "docs", "guide", "d1gest");
    passage(&dir, "docs", "code", "lib.rs", (1, 2), "loom");
    passage(&dir, "docs", "guide", "lib.rs", (1, 2), "loom");

    let hits = knowledge.search("docs", "loom", 10).expect("search");

    let pointers: Vec<(String, String)> = hits
        .iter()
        .map(|hit| (hit.folder.clone(), hit.rev.clone()))
        .collect();
    assert_eq!(
        pointers,
        vec![
            ("code".to_owned(), "c0ffee".to_owned()),
            ("guide".to_owned(), "d1gest".to_owned()),
        ]
    );
}

/// Adds one passage of `knowledge` with a title.
fn titled(dir: &Scratch, path: &str, title: &str, text: &str) {
    let db = Connection::open(&dir.db).expect("open the file");
    db.execute(
        "INSERT INTO passages (knowledge, folder, path, start_line, end_line, title, text)
         VALUES ('docs', 'guide', ?1, 1, 1, ?2, ?3)",
        params![path, title, text],
    )
    .expect("insert the passage");
}

/// What a passage is about weighs more than what it mentions: a passage
/// whose title holds the word outranks one whose text holds it more often.
#[test]
fn a_title_outranks_a_mention() {
    let dir = scratch("title");
    let knowledge = &dir.index;
    folder(&dir, "docs", "guide", "r1");
    titled(
        &dir,
        "a.md",
        "",
        "the loom rests on why, and the loom waits, and a loom is said again",
    );
    titled(
        &dir,
        "b.md",
        "Loom",
        "a frame that holds threads while a loom works",
    );

    let hits = knowledge.search("docs", "loom", 10).expect("search");

    assert_eq!(
        places(&hits),
        vec![("b.md".to_owned(), 1), ("a.md".to_owned(), 1)]
    );
}

/// Adds one passage with a title, marked as code or prose.
fn kind(dir: &Scratch, path: &str, title: &str, code: bool, text: &str) {
    let db = Connection::open(&dir.db).expect("open the file");
    db.execute(
        "INSERT INTO passages (knowledge, folder, path, start_line, end_line, code, title, text)
         VALUES ('docs', 'guide', ?1, 1, 1, ?2, ?3, ?4)",
        params![path, i64::from(code), title, text],
    )
    .expect("insert the passage");
}

/// A definition comes before code: a code passage that repeats the word
/// outranks the term's row as prose, and ranks below it as code, its score
/// multiplied by `CODE_WEIGHT`.
#[test]
fn code_ranks_below_a_definition() {
    let example = "state review\n  rests finished\n  rests failed\n  rests returned\n";
    let definition = "| rest | how a record held in a state has come to rest, as a weave's \
                      rests says: finished, failed, returned, or forwarded. |";
    let mut scores = Vec::new();
    for code in [false, true] {
        let dir = scratch(&format!("code_{code}"));
        folder(&dir, "docs", "guide", "r1");
        kind(
            &dir,
            "weavecode.md",
            "Weavecode / States rests",
            code,
            example,
        );
        kind(&dir, "glossary.md", "rest", false, definition);

        let hits = dir.index.search("docs", "rests", 10).expect("search");

        let first = hits.first().expect("a hit").path.clone();
        let example_score = hits
            .iter()
            .find(|hit| hit.path == "weavecode.md")
            .expect("the example")
            .score;
        scores.push(example_score);
        let expected = if code { "glossary.md" } else { "weavecode.md" };
        assert_eq!(first, expected, "code {code}: {hits:?}");
    }
    let weighed = scores[1] / scores[0];
    assert!(
        (weighed - CODE_WEIGHT).abs() < 1e-9,
        "the code score is the prose score times {CODE_WEIGHT}: {scores:?}"
    );
}
