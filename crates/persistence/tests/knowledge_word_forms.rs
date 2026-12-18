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
//! The knowledge index finds a word's other forms (`src/knowledge_index.rs`,
//! the `porter unicode61` tokenizer): "rests" finds "rest", and the other
//! way, through an index run over files, as a look-up asks it.

use std::fs;
use std::io;
use std::path::PathBuf;

use rusqlite::Connection;
use thread_flow_persistence::knowledge_index::{
    CoveredFolder, SCHEMA_VERSION, SqliteKnowledgeIndex,
};
use thread_flow_persistence::knowledge_query::match_expression;
use thread_flow_ports::knowledge::{Hit, Knowledge};

/// A folder no other test uses, with one covered folder `docs` in it; it is
/// removed when this drops.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let p =
            std::env::temp_dir().join(format!("gt_knowledge_forms_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("docs")).expect("make the folder");
        TempDir(p)
    }

    fn file(&self) -> PathBuf {
        self.0.join("index.db")
    }

    fn write(&self, path: &str, content: &str) {
        fs::write(self.0.join("docs").join(path), content).expect("write the file");
    }

    /// The index over `docs`, run once.
    fn indexed(&self) -> SqliteKnowledgeIndex {
        let root = self.0.join("docs");
        let mut index = SqliteKnowledgeIndex::open(&self.file())
            .expect("open the index")
            .with_coverage(move |_: &str| -> io::Result<Vec<CoveredFolder>> {
                Ok(vec![CoveredFolder {
                    folder: "docs".to_owned(),
                    root: root.clone(),
                    rev: "r1".to_owned(),
                }])
            });
        index.index("kb").expect("index run");
        index
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn paths(hits: &[Hit]) -> Vec<String> {
    hits.iter().map(|hit| hit.path.clone()).collect()
}

/// Each form of a word finds a passage holding the other: plural and
/// singular, verb and noun, both ways. The query's word is quoted
/// (`match_expression`), and the tokenizer stems a quoted word as well.
#[test]
fn a_word_finds_its_other_forms_both_ways() {
    let pairs = [("rests", "rest"), ("weaves", "weave"), ("cards", "card")];
    for (one, other) in pairs {
        for (written, asked) in [(one, other), (other, one)] {
            let dir = TempDir::new(&format!("{written}_{asked}"));
            dir.write("a.md", &format!("# Words\n\nthe {written} is here\n"));
            dir.write("b.md", "# Other\n\nnothing alike\n");
            let index = dir.indexed();

            assert_eq!(
                match_expression(asked).as_deref(),
                Some(format!("\"{asked}\"").as_str()),
                "the word goes in quoted"
            );
            let hits = index.search("kb", asked, 10).expect("search");

            assert_eq!(paths(&hits), vec!["a.md"], "{asked:?} finds {written:?}");
        }
    }
}

/// Text that is not English still indexes and is found as written: CJK, and
/// an accented word, with or without its accent.
#[test]
fn text_that_is_not_english_still_indexes() {
    let dir = TempDir::new("other_languages");
    dir.write("ja.md", "# 日本語\n\n文書 です\n");
    dir.write("de.md", "# Deutsch\n\ndie Größe ändert sich\n");
    let index = dir.indexed();

    assert_eq!(
        paths(&index.search("kb", "文書", 10).expect("search")),
        vec!["ja.md"]
    );
    assert_eq!(
        paths(&index.search("kb", "Größe", 10).expect("search")),
        vec!["de.md"]
    );
    assert_eq!(
        paths(&index.search("kb", "andert", 10).expect("search")),
        vec!["de.md"],
        "accents fold, as unicode61 does"
    );
}

/// `KB-derived`: a file made by the build before stemming (schema version 2)
/// is emptied and made again with the stemming tokenizer at open.
#[test]
fn an_index_from_before_stemming_is_made_again() {
    let dir = TempDir::new("before_stemming");
    {
        let db = Connection::open(dir.file()).expect("open the file");
        db.execute_batch(
            "CREATE TABLE indexed_folders (knowledge TEXT NOT NULL, folder TEXT NOT NULL, \
             rev TEXT NOT NULL, PRIMARY KEY (knowledge, folder));
             CREATE VIRTUAL TABLE passages USING fts5(knowledge UNINDEXED, folder UNINDEXED, \
             path UNINDEXED, start_line UNINDEXED, end_line UNINDEXED, title, text);
             INSERT INTO passages VALUES ('kb', 'docs', 'a.md', 1, 1, 'rest', 'rest');
             PRAGMA user_version = 2;",
        )
        .expect("make the version 2 shape");
    }
    const { assert!(SCHEMA_VERSION > 2) };

    drop(SqliteKnowledgeIndex::open(&dir.file()).expect("open the older file"));

    let db = Connection::open(dir.file()).expect("open the file");
    let sql: String = db
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name = 'passages'",
            [],
            |row| row.get(0),
        )
        .expect("the table");
    assert!(sql.contains("porter unicode61"), "{sql}");
    let left: i64 = db
        .query_row("SELECT count(*) FROM passages", [], |row| row.get(0))
        .expect("count");
    assert_eq!(left, 0, "the older passages are gone");
}

/// A glossary shaped like `design/glossary.md` and a guide that uses its
/// words, as Thread Flow's own words hold them.
const GLOSSARY: &str = "# Glossary

The words the design depends on.

| word | meaning |
|---|---|
| task | one piece of work with a requester, a doer, and a commitment. |
| card | one piece of work as the person sees it: a task, with its doer, and where it stands. |
| weave | a shared recipe for a kind of work, written as one file of weavecode. |
| rest | how a weave's record held in a state has come to rest, as the weave's `rests` says. |
";

const GUIDE: &str = "# Weavecode

A weave is one file. Each state says how a record rests when it leaves.

## States

```
state review
  rests finished when approved
  rests failed when refused
  rests returned when sent back
```

## Where a record shows

While a weave holds a record, Thread Flow shows it on a card, and the card
keeps only the record's id.
";

/// The question a look-up asks finds the glossary's row for its term first.
#[test]
fn a_terms_glossary_row_is_the_top_hit() {
    let dir = TempDir::new("glossary");
    dir.write("glossary.md", GLOSSARY);
    dir.write("weavecode.md", GUIDE);
    let index = dir.indexed();

    for (question, line) in [("what does rests mean", 10), ("what is a card", 8)] {
        let hits = index.search("kb", question, 3).expect("search");
        let top = hits.first().expect("a hit");
        assert_eq!(
            (top.path.as_str(), top.start(), top.end()),
            ("glossary.md", line, line),
            "{question:?}: {hits:?}"
        );
    }
}

/// A glossary shaped like `design/glossary.md`, with a term whose row is long
/// and a longer term that holds another.
const TERMS: &str = "# Glossary

The words the design depends on.

| word | meaning |
|---|---|
| card | one piece of work as the person sees it: a task, with its doer, and where it stands. |
| passage | the lines a knowledge base's hit points at, read from its folder at the hit's revision. |
| working memory | what a run has found in knowledge bases and holds for its character's next requests. |
| session | a character's state and memory across runs. |
| weave | a shared recipe for a kind of work, written as one file of weavecode; and that weave running. |
| weave's record | the thing a running weave holds, in one of the weave's states; a card keeps only its id. |
";

/// A guide shaped like `USING.md`: short rows that name a card, and steps that
/// use the glossary's words, so "card" is common and weighs little.
const SCREENS: &str = "# Using Thread Flow

## The screens

| Screen   | What it is for |
| -------- | -------------- |
| Home     | The one card that wants the person, and why |
| Cards    | Every card that is not ended, what needs the person first |
| New card | Start a card by saying the work |
| A card   | One piece of work, its draft, its moves |

## A card you do yourself

**Start:** New card. Say the work; the card shows on Cards.

## A weave holds a card's record

A card in a weave shows where the weave's record stands.

## Memory

A character's working memory holds the passages a run found.
";

/// `KB-term-first`: a question asking what a word is finds that word's
/// glossary row first, even when the word is so common that a short row
/// naming it twice scores higher; a how-to question still finds the guide.
#[test]
fn a_what_is_question_finds_the_terms_row_first() {
    let dir = TempDir::new("term_first");
    dir.write("glossary.md", TERMS);
    dir.write("using.md", SCREENS);
    let index = dir.indexed();

    for (question, path, line) in [
        ("what is a card", "glossary.md", 7),
        ("what is a passage", "glossary.md", 8),
        ("what is working memory", "glossary.md", 9),
        ("What is a Weave?", "glossary.md", 11),
        ("how do I start a new card", "using.md", 9),
    ] {
        let hits = index.search("kb", question, 3).expect("search");
        let top = hits.first().expect("a hit");
        assert_eq!(
            (top.path.as_str(), top.start(), top.end()),
            (path, line, line),
            "{question:?}: {hits:?}"
        );
    }
}
