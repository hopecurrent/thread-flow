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
//! The knowledge seam's lexical adapter (`specs/10-knowledge.md`, `KB-*`): a
//! base over a codebase and a document set, every hit a pointer at a revision,
//! and a rebuild that gives the same answers.

mod common;

use common::{Scratch, git, put, repo_with};
use proptest::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use thread_flow_domain::resource::Source;
use thread_flow_ports::Location;
use thread_flow_ports::knowledge::{
    FolderRev, Hit, IndexCondition, IndexKind, KnowledgePort, Lines,
};
use thread_flow_server::knowledge::LexicalIndex;
use thread_flow_service::resources::{Folder, MergePolicy};
use thread_flow_testkit::knowledge::{FakeKnowledge, base};

fn folder(id: &str, path: &Path) -> Folder {
    Folder {
        id: id.to_owned(),
        name: id.to_owned(),
        location: Location::local(path),
        remote: None,
        branch: String::from("main"),
        gate: vec![String::from("true")],
        place_root: None,
        merge: MergePolicy::Person,
        scripts: Vec::new(),
        patience: std::time::Duration::from_secs(86_400),
        source: Source::User,
    }
}

struct Built {
    _scratch: Scratch,
    code: PathBuf,
    docs: PathBuf,
    data: PathBuf,
    index: LexicalIndex,
}

fn built(test: &str) -> Built {
    let (scratch, code) = repo_with(
        test,
        &[
            ("src/lib.rs", "pub fn needle() {}\n// code needle\n"),
            ("README.md", "the code readme\n"),
        ],
    );
    let docs = scratch.join("docs");
    put(
        &docs.join("guide.md"),
        "the guide line\nthe needle is here\n",
    );
    put(&docs.join("other.md"), "nothing to find\n");
    let data = scratch.join("data");
    let mut index = LexicalIndex::new(&data);
    index
        .register_folder(&folder("code", &code))
        .expect("code registers");
    index
        .register_folder(&folder("docs", &docs))
        .expect("docs registers");
    index
        .register(&base("reference", &["code", "docs"]))
        .expect("the base registers");
    Built {
        _scratch: scratch,
        code,
        docs,
        data,
        index,
    }
}

fn hits_after(
    built: &mut Built,
    body: thread_flow_service::resources::Knowledge,
    most: usize,
) -> Vec<Hit> {
    built.index.register(&body).expect("register");
    built.index.index("reference").expect("index");
    built
        .index
        .search("reference", "needle", most)
        .expect("search")
}

fn resolve_git(root: &Path, hit: &Hit) -> Vec<String> {
    let text = git(root, &["show", &format!("{}:{}", hit.rev, hit.path)]);
    text.lines()
        .enumerate()
        .filter(|(at, _)| hit.lines.holds(at.saturating_add(1)))
        .map(|(_, line)| line.to_owned())
        .collect()
}

fn resolve_file(root: &Path, hit: &Hit) -> Vec<String> {
    let text = fs::read_to_string(root.join(&hit.path)).expect("the file");
    text.lines()
        .enumerate()
        .filter(|(at, _)| hit.lines.holds(at.saturating_add(1)))
        .map(|(_, line)| line.to_owned())
        .collect()
}

/// An index is derived from the covered folders (`KB-derived`).
#[test]
fn kb_index_a_base_over_code_and_docs_answers_a_query_from_each_folder() {
    let mut built = built("index-two");
    let run = built.index.index("reference").expect("index");
    assert!(run.is_fresh());
    assert_eq!(run.folders.len(), 2);
    assert_eq!(
        run.folders
            .iter()
            .find(|one| one.folder == "code")
            .map(|one| one.rev.as_str()),
        Some(git(&built.code, &["rev-parse", "HEAD"]).as_str())
    );
    let hits = built
        .index
        .search("reference", "needle", 10)
        .expect("search");
    assert!(hits.iter().any(|hit| hit.folder == "code"));
    assert!(hits.iter().any(|hit| hit.folder == "docs"));
    for hit in &hits {
        assert!(!hit.rev.is_empty());
        assert!(!hit.path.is_empty());
        assert!(hit.lines.start >= 1);
        assert!(hit.lines.end >= hit.lines.start);
        let lines = if hit.folder == "code" {
            resolve_git(&built.code, hit)
        } else {
            resolve_file(&built.docs, hit)
        };
        assert!(
            lines
                .iter()
                .any(|line| line.to_lowercase().contains("needle")),
            "{hit:?} names lines {lines:?}"
        );
    }
}

/// A stale base still answers a search, and every hit names the revision its index
/// stands on (`KB-stale`, `KB-resolve`).
#[test]
fn kb_state_a_base_is_fresh_then_stale_and_a_stale_hit_still_resolves() {
    let mut built = built("stale");
    let run = built.index.index("reference").expect("index");
    assert_eq!(
        built.index.state("reference").expect("state").state,
        IndexCondition::Fresh
    );
    let old = built
        .index
        .search("reference", "needle", 10)
        .expect("search")
        .into_iter()
        .find(|hit| hit.folder == "code")
        .expect("a code hit");
    let old_rev = old.rev.clone();
    put(
        &built.code.join("src/lib.rs"),
        "pub fn needle() {}\n// changed\n",
    );
    git(&built.code, &["add", "--all"]);
    git(&built.code, &["commit", "--quiet", "-m", "change"]);
    let state = built.index.state("reference").expect("state");
    assert_eq!(state.state, IndexCondition::Stale);
    assert_eq!(state.rev_of("code"), Some(&old_rev));
    let stale = built
        .index
        .search("reference", "needle", 10)
        .expect("search");
    let still = stale
        .iter()
        .find(|hit| hit.folder == "code" && hit.rev == old_rev)
        .expect("the old hit still answers");
    assert!(
        resolve_git(&built.code, still)
            .iter()
            .any(|line| line == "pub fn needle() {}")
    );
    assert_eq!(run.folders.len(), 2);
}

#[test]
fn kb_state_a_changed_ignore_list_makes_the_base_stale() {
    let mut built = built("config-change");
    built.index.index("reference").expect("index");
    let mut body = base("reference", &["code", "docs"]);
    body.ignore = vec![String::from("other.md")];
    built.index.register(&body).expect("register");
    assert_eq!(
        built.index.state("reference").expect("state").state,
        IndexCondition::Stale
    );
    built.index.index("reference").expect("rebuild");
    assert_eq!(
        built.index.state("reference").expect("state").state,
        IndexCondition::Fresh
    );
}

/// Removing an index loses no work: a rebuild from the folders answers the same hits
/// at the same revisions (`KB-derived`).
#[test]
fn kb_rebuild_deleting_the_index_and_building_again_gives_the_same_hits() {
    let mut built = built("rebuild");
    built.index.index("reference").expect("index");
    let first = built
        .index
        .search("reference", "needle", 10)
        .expect("search");
    fs::remove_dir_all(built.data.join("knowledge")).expect("the index goes");
    let second = built.index.index("reference").expect("rebuild");
    let again = built
        .index
        .search("reference", "needle", 10)
        .expect("search");
    assert_eq!(first, again);
    assert!(second.is_fresh());
}

/// The index writer writes only under the data folder, in the knowledge folder inside
/// it, and never inside a covered folder (`KB-location`).
#[test]
fn kb_index_writes_only_under_the_data_folder() {
    let mut built = built("write-location");
    built.index.index("reference").expect("index");
    assert!(built.data.join("knowledge/reference").is_dir());
    assert!(!built.code.join("knowledge").exists());
    assert!(!built.docs.join("knowledge").exists());
    assert!(
        built
            .data
            .join("knowledge/reference/current.json")
            .is_file()
    );
}

#[test]
fn kb_deny_a_denied_file_never_appears_in_a_hit() {
    let mut built = built("deny");
    put(&built.code.join("keys.pem"), "needle in a key\n");
    put(&built.code.join(".env"), "needle=1\n");
    put(&built.docs.join("secret.pem"), "needle in a document key\n");
    git(&built.code, &["add", "--all"]);
    git(&built.code, &["commit", "--quiet", "-m", "keys"]);
    built.index.index("reference").expect("index");
    let hits = built
        .index
        .search("reference", "needle", 100)
        .expect("search");
    assert!(!hits.iter().any(|hit| hit.path.ends_with(".pem")));
    assert!(!hits.iter().any(|hit| hit.path == ".env"));
    assert!(!hits.iter().any(|hit| hit.path.contains("secret")));
}

#[test]
fn kb_deny_keys_and_env_stay_out_even_with_an_empty_list() {
    let mut built = built("deny-empty");
    put(&built.code.join("id_rsa"), "a needle in a key\n");
    put(&built.code.join(".env"), "needle=1\n");
    git(&built.code, &["add", "--all"]);
    git(&built.code, &["commit", "--quiet", "-m", "keys"]);
    let mut body = base("reference", &["code", "docs"]);
    body.deny.clear();
    let hits = hits_after(&mut built, body, 100);
    assert!(!hits.iter().any(|hit| hit.path == ".env"));
    assert!(!hits.iter().any(|hit| hit.path == "id_rsa"));
}

#[test]
fn kb_ignore_an_ignored_file_never_appears_in_a_hit() {
    let mut built = built("ignore");
    put(
        &built.docs.join("ignored.md"),
        "needle in an ignored file\n",
    );
    let mut body = base("reference", &["code", "docs"]);
    body.ignore = vec![String::from("ignored.md")];
    let hits = hits_after(&mut built, body, 100);
    assert!(!hits.iter().any(|hit| hit.path == "ignored.md"));
}

#[test]
fn kb_binary_a_binary_file_is_not_indexed_by_name_or_content() {
    let mut built = built("binary");
    fs::write(built.docs.join("picture.png"), b"needle but a picture\n").expect("a png");
    fs::write(built.docs.join("blob.txt"), b"needle\0binary\n").expect("a blob");
    built.index.index("reference").expect("index");
    let hits = built
        .index
        .search("reference", "needle", 100)
        .expect("search");
    assert!(!hits.iter().any(|hit| hit.path == "picture.png"));
    assert!(!hits.iter().any(|hit| hit.path == "blob.txt"));
}

#[test]
fn kb_chunk_bounds_keep_a_range_inside_its_chunk() {
    let mut built = built("chunk");
    put(
        &built.docs.join("many.md"),
        "needle one\ngap\nneedle two\ngap\nneedle three\n",
    );
    let mut body = base("reference", &["code", "docs"]);
    body.chunk_lines = 1;
    body.chunk_bytes = 100;
    built.index.register(&body).expect("register");
    built.index.index("reference").expect("index");
    let hits = built
        .index
        .search("reference", "needle", 100)
        .expect("search");
    let many: Vec<&Hit> = hits.iter().filter(|hit| hit.path == "many.md").collect();
    assert_eq!(many.len(), 3);
    assert!(many.iter().all(|hit| hit.lines.count() == 1));
}

#[test]
fn kb_failed_a_failed_run_leaves_the_previous_index_usable() {
    let mut built = built("failed");
    built.index.index("reference").expect("index");
    let before = built
        .index
        .search("reference", "needle", 10)
        .expect("search");
    fs::remove_dir_all(&built.docs).expect("the documents go");
    let err = built
        .index
        .index("reference")
        .expect_err("the folder is gone");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    let state = built.index.state("reference").expect("state");
    assert_eq!(state.state, IndexCondition::Failed);
    assert!(state.reason.is_some());
    let after = built
        .index
        .search("reference", "needle", 10)
        .expect("the previous index answers");
    assert_eq!(before, after);
}

/// A lexical index is deterministic, uses no model call, and spends nothing, and the
/// two index kinds are its two words (`KB-index-kind`).
#[test]
fn kb_embedding_is_refused_by_the_lexical_adapter() {
    let mut built = built("embedding");
    let mut body = base("reference", &["docs"]);
    body.index = IndexKind::Embedding;
    built.index.register(&body).expect("register");
    let err = built.index.index("reference").expect_err("no embedding");
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
    assert_eq!(
        built.index.state("reference").expect("state").state,
        IndexCondition::Failed
    );
}

#[test]
fn kb_state_a_base_never_indexed_is_stale_with_no_revision() {
    let built = built("never");
    let state = built.index.state("reference").expect("state");
    assert_eq!(state.state, IndexCondition::Stale);
    assert!(state.folders.is_empty());
    assert!(
        built
            .index
            .search("reference", "needle", 10)
            .expect("search")
            .is_empty()
    );
}

#[test]
fn kb_ignore_a_place_folder_under_data_is_never_indexed() {
    let scratch = Scratch::new("places");
    let place = scratch.join("data/places/7");
    put(&place.join("work.txt"), "a needle in a place\n");
    let mut index = LexicalIndex::new(scratch.join("data"));
    index.add_folder("place", &place).expect("folder");
    index
        .register(&base("reference", &["place"]))
        .expect("base");
    let run = index.index("reference").expect("index");
    assert!(run.folders.is_empty());
    assert!(
        index
            .search("reference", "needle", 10)
            .expect("search")
            .is_empty()
    );
}

#[test]
fn kb_index_an_unregistered_folder_path_still_works() {
    let scratch = Scratch::new("direct");
    put(&scratch.join("docs/a.md"), "a direct needle\n");
    let mut index = LexicalIndex::new(scratch.join("data"));
    let run = index
        .index(scratch.join("docs").to_str().expect("a path"))
        .expect("index");
    assert_eq!(run.folders.len(), 1);
    let hits = index
        .search(scratch.join("docs").to_str().expect("a path"), "needle", 10)
        .expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "a.md");
    assert_eq!(hits[0].lines, Lines::new(1, 1));
}

/// The index path is a function of the base's id alone and stays under the data folder
/// (`KB-location`).
#[test]
fn kb_covers_and_revisions_are_the_bases_own_data() {
    let mut built = built("covers");
    assert!(built.index.index_root("reference").starts_with(&built.data));
    let run = built.index.index("reference").expect("index");
    let folders: Vec<FolderRev> = run.folders.clone();
    assert_eq!(folders.len(), 2);
    assert_eq!(IndexKind::Lexical.word(), "lexical");
}

/// The three calls the knowledge seam answers, and the hit each search gives
/// (`KB-calls`).
fn contract(index: &mut dyn KnowledgePort, folder: &str) {
    let run = index.index("reference").expect("index");
    assert_eq!(run.folders.len(), 1);
    let state = index.state("reference").expect("state");
    assert_eq!(state.state, IndexCondition::Fresh);
    assert_eq!(state.folders, run.folders);
    let hits = index.search("reference", "needle", 10).expect("search");
    assert!(!hits.is_empty());
    for hit in hits {
        assert_eq!(hit.folder, folder);
        assert!(!hit.rev.is_empty());
        assert!(hit.lines.count() >= 1);
    }
}

/// The knowledge seam answers exactly three calls: index, state, and search
/// (`KB-calls`).
#[test]
fn kb_contract_the_lexical_index_and_the_fake_answer_the_same_three_calls() {
    let scratch = Scratch::new("contract");
    let docs = scratch.join("docs");
    put(&docs.join("guide.md"), "a needle here\n");
    let mut real = LexicalIndex::new(scratch.join("data"));
    real.add_folder("docs", &docs).expect("folder");
    real.register(&base("reference", &["docs"])).expect("base");
    contract(&mut real, "docs");

    let mut fake = FakeKnowledge::new();
    fake.add_folder("docs", "rev-docs");
    fake.write("docs", "guide.md", "a needle here\n");
    fake.register(&base("reference", &["docs"])).expect("base");
    contract(&mut fake, "docs");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// Every hit names a real file at its revision, its lines are inside that file, and the
    /// index is not the authority for the file's content (`KB-resolve`, `KB-authority`).
    #[test]
    fn kb_property_every_hit_resolves_at_its_revision(lines in 1usize..30, at in 1usize..30) {
        prop_assume!(at <= lines);
        let scratch = Scratch::new("property");
        let docs = scratch.join("docs");
        let mut text = String::new();
        for line in 1..=lines {
            if line == at {
                text.push_str("a needle on this line\n");
            } else {
                text.push_str("a filler line\n");
            }
        }
        put(&docs.join("generated.md"), &text);
        let mut index = LexicalIndex::new(scratch.join("data"));
        index.index(docs.to_str().expect("a path")).expect("index");
        let state = index.state(docs.to_str().expect("a path")).expect("state");
        let hits = index
            .search(docs.to_str().expect("a path"), "needle", 10)
            .expect("search");
        prop_assert!(!hits.is_empty());
        let source = fs::read_to_string(docs.join("generated.md")).expect("the file");
        for hit in hits {
            prop_assert!(!hit.rev.is_empty());
            prop_assert_eq!(hit.lines, Lines::new(at, at));
            prop_assert!(source.lines().nth(at.saturating_sub(1)).is_some_and(|line| line.contains("needle")));
            prop_assert_eq!(state.rev_of(&hit.folder), Some(&hit.rev));
        }
    }
}
