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
//! The SQLite knowledge index keeps the knowledge port's contract end to end:
//! a real folder of files, a real index file, then `index`, `state`, and
//! `search` through the port alone (`specs/10-knowledge.md`, `KB-tests`).
//!
//! The port's own tests (`crates/ports/tests/knowledge.rs`) check the value
//! types, not a `Knowledge`, so there is no shared contract suite to run here
//! yet; this file checks the adapter by itself.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use thread_flow_persistence::knowledge_index::{CoveredFolder, SqliteKnowledgeIndex};
use thread_flow_ports::knowledge::{Hit, IndexCondition, Knowledge};

const BASE: &str = "reference";
const FOLDER: &str = "docs";

/// A folder of files and an index file beside it; both go when this drops.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let p = std::env::temp_dir().join(format!(
            "gt_knowledge_contract_{}_{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("folder")).expect("make the folder");
        Scratch(p)
    }

    fn folder(&self) -> PathBuf {
        self.0.join("folder")
    }

    fn write(&self, path: &str, content: &str) {
        let file = self.folder().join(path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).expect("make the parent");
        }
        fs::write(file, content).expect("write the file");
    }

    /// Opens the index with a coverage of the one folder at the revision
    /// `rev` holds when the run asks.
    fn open(&self, rev: &Arc<Mutex<String>>) -> SqliteKnowledgeIndex {
        let root = self.folder();
        let rev = Arc::clone(rev);
        SqliteKnowledgeIndex::open(&self.0.join("data").join("knowledge").join("index.db"))
            .expect("open the index")
            .with_coverage(move |_: &str| -> io::Result<Vec<CoveredFolder>> {
                Ok(vec![CoveredFolder {
                    folder: String::from(FOLDER),
                    root: root.clone(),
                    rev: rev.lock().expect("the revisions").clone(),
                }])
            })
    }

    /// Opens the index with a coverage of each folder id and revision
    /// `covered` holds when the index asks, all over the one folder of files.
    fn open_covering(&self, covered: &Arc<Mutex<Vec<(String, String)>>>) -> SqliteKnowledgeIndex {
        let root = self.folder();
        let covered = Arc::clone(covered);
        SqliteKnowledgeIndex::open(&self.0.join("data").join("knowledge").join("index.db"))
            .expect("open the index")
            .with_coverage(move |_: &str| -> io::Result<Vec<CoveredFolder>> {
                Ok(covered
                    .lock()
                    .expect("the coverage")
                    .iter()
                    .map(|(folder, rev)| CoveredFolder {
                        folder: folder.clone(),
                        root: root.clone(),
                        rev: rev.clone(),
                    })
                    .collect())
            })
    }

    fn fill(&self) {
        self.write(
            "guide.md",
            "# Starting\n\nOpen the program and pick a folder.\n\n\
             ## Lanterns\n\nA lantern marks a thread the heron watches.\n\
             It stays lit until the thread closes.\n",
        );
        self.write("notes.txt", "The otter keeps the river notes.\n");
        self.write(
            "deeper/plan.md",
            "# Plan\n\nNothing here names the birds.\n",
        );
    }

    /// Lines `start` through `end` (from 1, both included) of `path`, read
    /// from the folder, not from the index (`KB-authority`).
    fn lines(&self, hit: &Hit) -> String {
        let text = fs::read_to_string(self.folder().join(&hit.path)).expect("read the file");
        let all: Vec<&str> = text.lines().collect();
        assert!(
            hit.start() >= 1 && hit.end() <= all.len() && hit.start() <= hit.end(),
            "the hit's lines {:?} are inside {} ({} lines) (KB-resolve)",
            hit.lines,
            hit.path,
            all.len()
        );
        all[hit.start() - 1..hit.end()].join("\n")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The pointers of `hits`, scores left out.
fn pointers(hits: &[Hit]) -> Vec<(String, String, String, (usize, usize))> {
    hits.iter()
        .map(|h| {
            (
                h.folder.clone(),
                h.path.clone(),
                h.rev.clone(),
                h.lines.into(),
            )
        })
        .collect()
}

/// `KB-calls`, `KB-hit`, `KB-resolve`, `KB-state`, `KB-stale`, `KB-rebuild`:
/// a search finds the lines that hold its words, each hit a pointer at its
/// revision; a run at the same revision changes no answer; a run at a new
/// revision drops the old text and finds the new.
#[test]
fn kb_contract_the_sqlite_index_answers_pointers_that_resolve_at_their_revision() {
    let dir = Scratch::new("contract");
    dir.fill();
    let rev = Arc::new(Mutex::new(String::from("rev-one")));
    let mut index = dir.open(&rev);

    // KB-state: a base never indexed is stale with no revision.
    let before = index.state(BASE).expect("state before");
    assert_eq!(before.condition(), IndexCondition::Stale);
    assert!(before.folders.is_empty());
    assert_eq!(before.rev_of(FOLDER), None);

    let run = index.index(BASE).expect("index");
    assert_eq!(
        run.state.rev_of(FOLDER).map(String::as_str),
        Some("rev-one")
    );

    // KB-state: the revision the folder was indexed at.
    let after = index.state(BASE).expect("state after");
    assert_eq!(after.rev_of(FOLDER).map(String::as_str), Some("rev-one"));

    // KB-hit, KB-resolve: the hit points at the file and the lines that hold
    // the words, at the revision indexed.
    let hits = index.search(BASE, "heron", 10).expect("search");
    assert_eq!(hits.len(), 1, "{hits:?}");
    let hit = &hits[0];
    assert_eq!(hit.folder, FOLDER);
    assert_eq!(hit.path, "guide.md");
    assert_eq!(hit.rev, "rev-one");
    assert!(hit.score > 0.0);
    let held = dir.lines(hit);
    assert!(held.contains("heron"), "lines {:?}: {held:?}", hit.lines);
    assert!(
        !held.contains("Open the program"),
        "the hit names its section, not the whole file: {held:?}"
    );

    let deeper = index.search(BASE, "birds", 10).expect("search deeper");
    assert_eq!(pointers(&deeper)[0].1, "deeper/plan.md");
    assert!(dir.lines(&deeper[0]).contains("birds"));

    // KB-rebuild: a second run at the same revision changes no answer.
    let otter = index.search(BASE, "otter", 10).expect("search otter");
    assert_eq!(otter.len(), 1);
    index.index(BASE).expect("index again");
    assert_eq!(index.search(BASE, "heron", 10).expect("again"), hits);
    assert_eq!(index.search(BASE, "otter", 10).expect("again"), otter);

    // The file changes and the folder's revision moves.
    dir.write("notes.txt", "The beaver keeps the river notes now.\n");
    *rev.lock().expect("the revisions") = String::from("rev-two");

    // KB-stale: before a run the base still answers, at the old revision, and
    // its state names that revision.
    let stale = index.search(BASE, "otter", 10).expect("stale search");
    assert_eq!(pointers(&stale), pointers(&otter));
    let state = index.state(BASE).expect("stale state");
    assert_eq!(state.condition(), IndexCondition::Stale);
    assert_eq!(state.rev_of(FOLDER).map(String::as_str), Some("rev-one"));

    // KB-rebuild: a run at the new revision drops the old text and finds the
    // new, at the new revision.
    index.index(BASE).expect("index the change");
    assert!(index.search(BASE, "otter", 10).expect("old").is_empty());
    let beaver = index.search(BASE, "beaver", 10).expect("new");
    assert_eq!(beaver.len(), 1);
    assert_eq!(beaver[0].path, "notes.txt");
    assert_eq!(beaver[0].rev, "rev-two");
    assert!(dir.lines(&beaver[0]).contains("beaver"));
    let moved = index.state(BASE).expect("state moved");
    assert_eq!(moved.rev_of(FOLDER).map(String::as_str), Some("rev-two"));
}

/// `KB-state`: a base indexed at every folder's current revision is fresh.
#[test]
fn kb_state_an_index_at_the_current_revision_is_fresh() {
    let dir = Scratch::new("fresh");
    dir.fill();
    let rev = Arc::new(Mutex::new(String::from("rev-one")));
    let mut index = dir.open(&rev);
    index.index(BASE).expect("index");
    let state = index.state(BASE).expect("state");
    assert_eq!(state.condition(), IndexCondition::Fresh);
    assert_eq!(state.rev_of(FOLDER).map(String::as_str), Some("rev-one"));
}

/// A coverage's folders, each an id and its current revision.
fn covering(folders: &[(&str, &str)]) -> Vec<(String, String)> {
    folders
        .iter()
        .map(|(folder, rev)| (String::from(*folder), String::from(*rev)))
        .collect()
}

/// The condition of the base, and each folder listed with its revision.
fn standing(index: &SqliteKnowledgeIndex) -> (IndexCondition, Vec<(String, String)>) {
    let state = index.state(BASE).expect("state");
    let folders = state.folders.iter();
    (
        state.condition(),
        folders.map(|f| (f.folder.clone(), f.rev.clone())).collect(),
    )
}

/// Indexes a base over `before`, moves its coverage to `after`, and checks
/// that it is stale at the revisions indexed until a run makes it fresh.
fn stale_until_indexed(name: &str, before: &[(&str, &str)], after: &[(&str, &str)]) {
    let dir = Scratch::new(name);
    dir.fill();
    let covered = Arc::new(Mutex::new(covering(before)));
    let mut index = dir.open_covering(&covered);
    index.index(BASE).expect("index");
    assert_eq!(standing(&index), (IndexCondition::Fresh, covering(before)));

    *covered.lock().expect("the coverage") = covering(after);
    assert_eq!(standing(&index), (IndexCondition::Stale, covering(before)));

    index.index(BASE).expect("index again");
    assert_eq!(standing(&index), (IndexCondition::Fresh, covering(after)));
}

/// `KB-state`, `KB-stale`: one folder of two moved, so the base is stale at
/// the revisions indexed.
#[test]
fn kb_state_a_folder_at_a_new_revision_makes_the_base_stale() {
    stale_until_indexed(
        "moved",
        &[("docs", "rev-one"), ("guides", "rev-one")],
        &[("docs", "rev-one"), ("guides", "rev-two")],
    );
}

/// `KB-state`: a folder added to the base was never indexed, so the base is
/// stale and lists no revision for it.
#[test]
fn kb_state_a_folder_added_to_the_base_makes_it_stale() {
    stale_until_indexed(
        "added",
        &[("docs", "rev-one")],
        &[("docs", "rev-one"), ("guides", "rev-one")],
    );
}

/// `KB-state`: the index still holds a folder the base dropped, so the base
/// is stale until a run forgets it.
#[test]
fn kb_state_a_folder_dropped_from_the_base_makes_it_stale() {
    stale_until_indexed(
        "dropped",
        &[("docs", "rev-one"), ("guides", "rev-one")],
        &[("docs", "rev-one")],
    );
}

/// `KB-state`: a base the coverage answers no folder for was never indexed,
/// so it is stale with no revision, not fresh for want of a difference.
#[test]
fn kb_state_a_base_with_no_covered_folder_is_stale_with_no_revision() {
    let dir = Scratch::new("unknown");
    let index = dir.open_covering(&Arc::new(Mutex::new(Vec::new())));
    assert_eq!(standing(&index), (IndexCondition::Stale, Vec::new()));
}
