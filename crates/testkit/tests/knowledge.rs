// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The knowledge seam's fake (`specs/10-knowledge.md`, `KB-tests`): every
//! call, every answer, and one trouble class for each refusal.

use std::sync::Arc;
use thread_flow_ports::knowledge::{Hit, IndexCondition, Knowledge, Lines};
use thread_flow_testkit::knowledge::{FakeKnowledge, Trouble, base};

fn fake() -> FakeKnowledge {
    let mut fake = FakeKnowledge::new();
    fake.add_folder("code", "rev-code");
    fake.add_folder("docs", "rev-docs");
    fake.write("code", "src/lib.rs", "fn needle() {}\n");
    fake.write("docs", "guide.md", "the needle\n");
    fake.register(&base("reference", &["code", "docs"]))
        .expect("the base registers");
    fake
}

#[test]
fn kb_fake_a_base_is_stale_until_it_is_indexed_and_fresh_after() {
    let mut fake = fake();
    assert_eq!(
        fake.state("reference").expect("state").state,
        IndexCondition::Stale
    );
    let run = fake.index("reference").expect("index");
    assert!(run.is_fresh());
    assert_eq!(fake.indexes(), 1);
    assert_eq!(
        fake.state("reference").expect("state").state,
        IndexCondition::Fresh
    );
}

#[test]
fn kb_fake_a_hit_names_both_folders_at_their_revisions() {
    let mut fake = fake();
    fake.index("reference").expect("index");
    let hits = fake.search("reference", "needle", 10).expect("search");
    assert_eq!(hits.len(), 2);
    assert!(
        hits.iter()
            .any(|hit| hit.folder == "code" && hit.rev == "rev-code")
    );
    assert!(
        hits.iter()
            .any(|hit| hit.folder == "docs" && hit.rev == "rev-docs")
    );
    assert!(hits.iter().all(|hit| hit.lines.count() == 1));
    assert_eq!(fake.searches(), 1);
}

#[test]
fn kb_fake_a_moved_revision_makes_the_base_stale_and_still_answers() {
    let mut fake = fake();
    fake.index("reference").expect("index");
    fake.set_rev("code", "rev-two");
    assert_eq!(
        fake.state("reference").expect("state").state,
        IndexCondition::Stale
    );
    let hits = fake.search("reference", "needle", 10).expect("search");
    assert!(hits.iter().any(|hit| hit.rev == "rev-code"));
}

#[test]
fn kb_fake_a_denied_file_is_never_hit() {
    let mut fake = fake();
    fake.write("docs", "secret.pem", "the needle\n");
    fake.index("reference").expect("index");
    let hits = fake.search("reference", "needle", 100).expect("search");
    assert!(!hits.iter().any(|hit| hit.path.ends_with(".pem")));
}

#[test]
fn kb_fake_refuses_each_trouble_by_its_own_kind() {
    let fake = fake();
    fake.with_trouble(Some(Trouble::Missing));
    assert_eq!(
        fake.search("reference", "needle", 1)
            .expect_err("missing")
            .kind(),
        std::io::ErrorKind::NotFound
    );
    fake.with_trouble(Some(Trouble::Unsupported));
    assert_eq!(
        fake.state("reference").expect_err("unsupported").kind(),
        std::io::ErrorKind::Unsupported
    );
    fake.with_trouble(Some(Trouble::Refused));
    assert_eq!(
        fake.search("reference", "needle", 1)
            .expect_err("refused")
            .kind(),
        std::io::ErrorKind::PermissionDenied
    );
}

#[test]
fn kb_fake_keeps_a_handle_to_its_state() {
    let fake = fake();
    assert!(Arc::ptr_eq(&fake.held(), &fake.held()));
}

#[test]
fn kb_fake_hit_has_a_pointer_and_no_content() {
    let mut fake = fake();
    fake.index("reference").expect("index");
    let hits: Vec<Hit> = fake.search("reference", "needle", 10).expect("search");
    assert!(hits.iter().any(|hit| {
        hit.pointer().0 == "code"
            && hit.pointer().1 == "src/lib.rs"
            && hit.lines == Lines::new(1, 1)
    }));
}
