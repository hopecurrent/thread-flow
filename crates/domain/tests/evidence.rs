// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]

//! A card's evidence: what a pointer is, its bounds, and the refusal of a
//! character's draft without one (`TASK-evidence`).

use std::time::UNIX_EPOCH;
use thread_flow_domain::commitment::{Terms, What};
use thread_flow_domain::entry::{Change, Entry, Refused, Writer, apply, replay};
use thread_flow_domain::evidence::{EVIDENCE_BYTES, Evidence, Pointer};
use thread_flow_domain::graph::{Graph, TaskId};
use thread_flow_domain::task::{Doer, DoerId, DoneWhen};

fn terms(text: &str) -> Terms {
    Terms {
        what: What::new(text).expect("a what"),
        by: None,
    }
}

fn evidence(text: &str) -> Evidence {
    Evidence::new(text).expect("evidence")
}

fn draft(evidence: Option<Evidence>, author: Option<DoerId>) -> Change {
    Change::Draft {
        terms: terms("read the folder"),
        done_when: DoneWhen::Person,
        doer: Doer::Nobody,
        evidence,
        author,
    }
}

#[test]
fn task_evidence_a_pointer_is_one_to_five_hundred_bytes_with_no_control_character() {
    assert!(Evidence::new("").is_err());
    assert!(Evidence::new("a\nb").is_err());
    assert!(Evidence::new(&"x".repeat(EVIDENCE_BYTES)).is_ok());
    assert!(Evidence::new(&"x".repeat(EVIDENCE_BYTES + 1)).is_err());
}

#[test]
fn task_evidence_a_file_pointer_names_a_folder_path_revision_and_lines() {
    let one = Pointer::parse("folder/src/lib.rs@abc123:10-20").expect("a pointer");
    assert_eq!(one.folder, "folder");
    assert_eq!(one.path, "src/lib.rs");
    assert_eq!(one.rev, "abc123");
    assert_eq!((one.start, one.end), (Some(10), Some(20)));
    assert_eq!(one.text(), "folder/src/lib.rs@abc123:10-20");
}

#[test]
fn task_evidence_a_person_may_draft_without_one() {
    let mut graph = Graph::new();
    apply(&mut graph, &draft(None, None)).expect("the person's draft");
    assert_eq!(
        graph
            .task(TaskId::numbered(0))
            .and_then(|task| task.evidence()),
        None
    );
}

#[test]
fn task_evidence_a_character_draft_without_one_is_refused() {
    let mut graph = Graph::new();
    let refused = apply(
        &mut graph,
        &draft(
            None,
            Some(DoerId::Character {
                name: String::from("auditor"),
                model: String::from("auditor-model"),
            }),
        ),
    )
    .expect_err("no evidence");
    assert_eq!(refused, Refused::NoEvidence);
    assert!(graph.ids().is_empty());
}

#[test]
fn task_evidence_the_matching_pointer_round_trips_and_stays_through_a_later_change() {
    let entries = vec![
        Entry {
            writer: Writer::Person,
            at: UNIX_EPOCH,
            change: draft(
                Some(evidence("folder/a.rs@abc:1-2")),
                Some(DoerId::Character {
                    name: String::from("auditor"),
                    model: String::from("auditor-model"),
                }),
            ),
        },
        Entry {
            writer: Writer::Person,
            at: UNIX_EPOCH,
            change: Change::Brief {
                task: TaskId::numbered(0),
                brief: String::from("the brief"),
            },
        },
    ];
    let graph = replay(&entries).expect("the entries apply");
    let task = graph.task(TaskId::numbered(0)).expect("the card");
    assert_eq!(
        task.evidence().map(Evidence::as_str),
        Some("folder/a.rs@abc:1-2")
    );
    assert_eq!(task.brief(), "the brief");
}
