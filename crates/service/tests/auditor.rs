// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails with a panic and an expect (ADR 0016)"
)]

//! The auditor proposes cards with pointers that resolve, refuses a duplicate
//! or an empty pointer, and leaves the person's moves alone (`AUD-*`,
//! `TASK-evidence`).

mod common;

use std::path::Path;
use std::time::{Duration, SystemTime};

use thread_flow_domain::commitment::{Move, Party};
use thread_flow_domain::entry::{Change, Writer};
use thread_flow_domain::evidence::Evidence;
use thread_flow_domain::graph::TaskId;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Question, Tool};
use thread_flow_ports::{ProposalDraft, Store};
use thread_flow_service::auditor::{self, Pin};
use thread_flow_service::cards;
use thread_flow_service::fakes::{InPlace, MemoryFiles};

fn at() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

fn draft(text: &str, evidence: &str) -> ProposalDraft {
    ProposalDraft {
        what: text.to_owned(),
        brief: String::from("what the folder asks for"),
        needs: Vec::new(),
        evidence: evidence.to_owned(),
    }
}

fn source() -> InPlace {
    InPlace::new("/work".into())
}

fn files() -> MemoryFiles {
    let files = MemoryFiles::new();
    files.put("/work/a.rs", b"one\ntwo\nthree\n");
    files
}

fn pin(files: &MemoryFiles) -> Pin {
    let source = source();
    let rev = auditor::rev_of(files, &source, 0, Path::new("/work"));
    Pin::new("folder", &rev)
}

#[test]
fn aud_propose_an_intake_run_adds_a_draft_with_resolving_evidence() {
    let mut store = MemoryStore::new();
    let files = files();
    let source = source();
    let pin = pin(&files);
    let author = auditor::author_of("auditor");
    let made = auditor::propose(
        &mut store,
        &files,
        &source,
        Path::new("/work"),
        at(),
        &author,
        &pin,
        &[draft("write the help", "a.rs:1-2")],
    )
    .expect("a proposal");
    assert_eq!(made, vec![0]);
    let board = cards::load(&store).expect("the board");
    let task = board.graph.task(TaskId::numbered(0)).expect("the card");
    assert_eq!(
        task.evidence().map(Evidence::as_str),
        Some(format!("a.rs@{}:1-2", pin.rev).as_str())
    );
    let entry = store.entries().expect("entries").remove(0);
    assert_eq!(entry.writer, Writer::Person);
    let Change::Draft {
        author: recorded,
        evidence,
        ..
    } = entry.change
    else {
        panic!("a draft");
    };
    assert_eq!(recorded, Some(author));
    assert!(evidence.is_some());
}

/// One proposal with `evidence`, refused, and the store it wrote nothing to.
fn refused(evidence: &str) -> (MemoryStore, String) {
    let mut store = MemoryStore::new();
    let files = files();
    let source = source();
    let pin = pin(&files);
    let error = auditor::propose(
        &mut store,
        &files,
        &source,
        Path::new("/work"),
        at(),
        &auditor::author_of("auditor"),
        &pin,
        &[draft("write the help", evidence)],
    )
    .expect_err("the proposal is refused");
    assert!(store.entries().expect("entries").is_empty());
    (store, error)
}

#[test]
fn aud_propose_a_character_draft_without_a_pointer_is_refused() {
    let (_, error) = refused("");
    assert!(error.contains("no evidence"), "{error}");
}

#[test]
fn aud_evidence_a_pointer_to_a_missing_path_is_refused_by_name() {
    let (_, error) = refused("missing.rs:1");
    assert!(error.contains("missing.rs"), "{error}");
}

#[test]
fn aud_evidence_a_pointer_at_a_stale_revision_is_refused_by_name() {
    let (_, error) = refused("a.rs@old:1-2");
    assert!(error.contains("old"), "{error}");
    assert!(error.contains("the run read"), "{error}");
}

#[test]
fn aud_dedupe_a_pointer_already_on_a_live_card_is_refused() {
    let mut store = MemoryStore::new();
    let files = files();
    let source = source();
    let pin = pin(&files);
    let author = auditor::author_of("auditor");
    auditor::propose(
        &mut store,
        &files,
        &source,
        Path::new("/work"),
        at(),
        &author,
        &pin,
        &[draft("write the help", "a.rs:1-2")],
    )
    .expect("the first proposal");
    let error = auditor::propose(
        &mut store,
        &files,
        &source,
        Path::new("/work"),
        at(),
        &author,
        &pin,
        &[draft("write the help", "a.rs:1-2")],
    )
    .expect_err("a duplicate");
    assert!(error.contains("already on a live card"), "{error}");
    assert_eq!(store.entries().expect("entries").len(), 1);
}

#[test]
fn aud_bound_a_run_that_would_exceed_sixteen_drafts_is_refused_by_name() {
    let mut store = MemoryStore::new();
    let files = files();
    let source = source();
    let pin = pin(&files);
    let cards: Vec<ProposalDraft> = (1..=17)
        .map(|at| draft(&format!("card {at}"), "a.rs:1-2"))
        .collect();
    let error = auditor::propose(
        &mut store,
        &files,
        &source,
        Path::new("/work"),
        at(),
        &auditor::author_of("auditor"),
        &pin,
        &cards,
    )
    .expect_err("over the bound");
    assert!(error.contains("16"), "{error}");
    assert!(store.entries().expect("entries").is_empty());
}

#[test]
fn aud_actions_a_proposed_draft_keeps_the_persons_withdraw() {
    let mut store = MemoryStore::new();
    let files = files();
    let source = source();
    let pin = pin(&files);
    auditor::propose(
        &mut store,
        &files,
        &source,
        Path::new("/work"),
        at(),
        &auditor::author_of("auditor"),
        &pin,
        &[draft("write the help", "a.rs:1-2")],
    )
    .expect("the proposal");
    let mut board = cards::load(&store).expect("the board");
    let id = TaskId::numbered(0);
    assert!(cards::actions(&board, id).contains(&thread_flow_protocol::Action::Withdraw));
    cards::write(
        &mut store,
        &mut board.graph,
        Writer::Person,
        at(),
        Change::Make {
            task: id,
            by: Party::Requester,
            mv: Move::Ask,
        },
    )
    .expect("the person asks");
    let board = cards::load(&store).expect("the board");
    assert!(cards::actions(&board, id).contains(&thread_flow_protocol::Action::Withdraw));
}

#[test]
fn aud_dedupe_a_run_on_an_unchanged_folder_adds_nothing_the_second_time() {
    let mut store = MemoryStore::new();
    let files = files();
    let source = source();
    let pin = pin(&files);
    let author = auditor::author_of("auditor");
    let first = auditor::propose(
        &mut store,
        &files,
        &source,
        Path::new("/work"),
        at(),
        &author,
        &pin,
        &[draft("write the help", "a.rs:1-2")],
    )
    .expect("the first proposal");
    let before = store.entries().expect("entries").len();
    assert!(
        auditor::propose(
            &mut store,
            &files,
            &source,
            Path::new("/work"),
            at(),
            &author,
            &pin,
            &[draft("write the help", "a.rs:1-2")],
        )
        .is_err()
    );
    assert_eq!(first.len(), 1);
    assert_eq!(store.entries().expect("entries").len(), before);
}

#[test]
fn aud_template_the_auditor_has_only_the_read_propose_and_look_up_tools() {
    let template: thread_flow_service::resources::CharacterTemplate =
        toml::from_str(include_str!("../../../templates/characters/auditor.toml"))
            .expect("the auditor template");
    template.check().expect("a valid template");
    assert_eq!(
        template
            .tools
            .iter()
            .map(|tool| tool.name())
            .collect::<Vec<_>>(),
        ["read", "ls", "find", "grep", "propose", "look-up"]
    );
    assert_eq!(
        template
            .permissions
            .get(thread_flow_protocol::ActionKind::ChangeFile),
        thread_flow_protocol::Permission::Never
    );
    assert_eq!(
        template
            .permissions
            .get(thread_flow_protocol::ActionKind::Send),
        thread_flow_protocol::Permission::Never
    );
}

/// The permissions an auditor's run is given: it reads and proposes, and
/// changes no file (`AUD-template`).
fn auditor_permissions() -> thread_flow_service::permissions::Permissions {
    thread_flow_service::permissions::Permissions::none()
        .with(
            thread_flow_protocol::ActionKind::CallAi,
            thread_flow_protocol::Permission::Alone,
        )
        .with(
            thread_flow_protocol::ActionKind::WriteEntry,
            thread_flow_protocol::Permission::Alone,
        )
        .with(
            thread_flow_protocol::ActionKind::ReadSource,
            thread_flow_protocol::Permission::Alone,
        )
        .with(
            thread_flow_protocol::ActionKind::ChangeFile,
            thread_flow_protocol::Permission::Never,
        )
}

/// Settings for an auditor's run: read and propose, and change no file.
fn auditor_settings() -> thread_flow_service::core::Settings {
    let mut settings = common::settings();
    settings.tools = vec![Tool::Read, Tool::Propose];
    settings.permissions = auditor_permissions();
    settings
}

/// A kit over `settings`, with the file every auditor test reads, and an
/// auditor's run started on a fresh card.
fn auditor_kit(settings: thread_flow_service::core::Settings) -> common::Kit {
    let mut kit = common::kit_with(settings);
    kit.files.put("/work/a.rs", b"one\ntwo\nthree\n");
    kit.ready();
    let _ = kit.intent(thread_flow_protocol::Intent::NewCard {
        what: String::from("read the folder and propose the work"),
        doer: thread_flow_protocol::DoerChoice::Character,
        waits_on: Vec::new(),
        request: String::from("audit-1"),
    });
    kit
}

/// Asks the host to propose one draft with `evidence`, giving its answer.
fn propose(kit: &mut common::Kit, evidence: &str) -> thread_flow_ports::host::Outcome {
    kit.ask(
        0,
        Question::Propose {
            cards: vec![ProposalDraft {
                what: String::from("write the help"),
                brief: String::new(),
                needs: Vec::new(),
                evidence: evidence.to_owned(),
            }],
        },
    )
}

#[test]
fn aud_template_a_run_reads_the_folder_and_proposes_without_a_change_file_permission() {
    let mut kit = auditor_kit(auditor_settings());
    let permit = kit.permit(0, "read", serde_json::json!({ "path": "/work/a.rs" }));
    assert!(
        matches!(permit, thread_flow_ports::host::Outcome::Allowed),
        "{permit:?}"
    );
    let outcome = propose(&mut kit, "a.rs:1-2");
    assert!(
        matches!(outcome, thread_flow_ports::host::Outcome::Done),
        "{outcome:?}"
    );
    let card = kit.card(1);
    assert_eq!(card.state, thread_flow_protocol::StateName::Draft);
    assert!(card.evidence.is_some());
}

/// `AUD-bound`: the core chooses no folder for an auditor's run. It reads the
/// one folder the person registered, and the pointer it proposes names the
/// path alone — the folder stays on the run's pin, which resolves the file
/// (ADR 0034).
#[test]
fn aud_folder_a_run_reads_the_one_folder_the_person_registered() {
    use std::fs;
    use std::sync::{Arc, Mutex};
    use thread_flow_service::resources::{Folder, Registry};

    let scratch = common::Scratch::new("aud-folder");
    let repo = scratch.join("repo");
    fs::create_dir_all(&repo).expect("the folder");
    let places = scratch.join("places");
    fs::create_dir_all(&places).expect("the place root");
    let body = serde_json::json!({
        "id": "repo",
        "name": "Repo",
        "location": repo.display().to_string(),
        "default_branch": "main",
        "gate": "true",
        "place_root": places.display().to_string(),
    })
    .to_string();
    let mut store = MemoryStore::new();
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("a registry");
    let folder = Folder::from_json(&body).expect("a folder");
    registry
        .add_folder(&mut store, folder, common::at())
        .expect("the folder registers");

    let mut settings = auditor_settings();
    settings.registry = Arc::new(Mutex::new(registry));
    let mut kit = auditor_kit(settings);
    let outcome = propose(&mut kit, "a.rs:1-2");
    assert!(
        matches!(outcome, thread_flow_ports::host::Outcome::Done),
        "{outcome:?}"
    );
    let evidence = kit.card(1).evidence.expect("the evidence");
    assert!(evidence.starts_with("a.rs@"), "{evidence}");
    assert!(!evidence.contains("repo"), "{evidence}");
}
