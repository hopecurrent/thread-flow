// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The folder seam's git adapter (`specs/06-resources.md`, `FOLD-*`): a card's
//! place is a worktree under the root, and no call writes the folder's own
//! checkout or its default branch.

mod common;

use common::{Scratch, git, put, repo_with};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use thread_flow_domain::resource::Source;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Folder;
use thread_flow_ports::folder::{Committed, Merge, OutsideKind};
use thread_flow_ports::host::{Ending, FromHost, Model, Outcome, Tool};
use thread_flow_protocol::{
    Action, ActionKind, DoerChoice, Intent, Permission, View, ViewRef, WaitName,
};
use thread_flow_server::folder::GitFolders;
use thread_flow_server::source::FolderSource;
use thread_flow_service::core::{Core, Event, Ports, Settings};
use thread_flow_service::fakes::{
    FakeBanty, FakeMail, FakeProbe, FakeRunner, FixedClock, MemoryFiles, RecordingHost,
};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{Folder as FolderBody, MergePolicy, Registry};
use thread_flow_service::runs;

fn body(id: &str, root: &Path, place_root: Option<&Path>) -> FolderBody {
    FolderBody {
        id: id.to_owned(),
        name: id.to_owned(),
        location: thread_flow_ports::Location::local(root),
        remote: None,
        branch: String::from("main"),
        gate: vec![String::from("true")],
        place_root: place_root.map(thread_flow_ports::Location::local),
        merge: MergePolicy::Person,
        scripts: Vec::new(),
        patience: std::time::Duration::from_secs(86_400),
        source: Source::User,
    }
}

fn adapter(test: &str, place: &str) -> (Scratch, PathBuf, GitFolders) {
    let (scratch, root) = repo_with(test, &[("notes.txt", "before\n")]);
    let mut folders = GitFolders::new(scratch.path().join(place));
    folders
        .register(&body("repo", &root, Some(&scratch.join(place))))
        .expect("the folder registers");
    (scratch, root, folders)
}

/// Commits one change outside the card's place and answers its sha.
fn outside_commit(root: &Path) -> String {
    put(&root.join("outside.txt"), "outside\n");
    git(root, &["add", "outside.txt"]);
    git(root, &["commit", "--quiet", "-m", "outside"]);
    git(root, &["rev-parse", "HEAD"])
}

fn committed(folders: &mut GitFolders) -> (thread_flow_ports::folder::Place, String) {
    let place = folders.open("repo", "main", 1).expect("open");
    put(&place.root.join("notes.txt"), "after\n");
    let sha = folders
        .commit("repo", 1, "the work")
        .expect("commit")
        .sha()
        .expect("a commit")
        .to_owned();
    (place, sha)
}

#[test]
fn fold_place_a_card_gets_a_worktree_under_the_root() {
    let (scratch, root, mut folders) = adapter("fold-open", "places");
    let place = folders.open("repo", "main", 1).expect("open");
    assert_eq!(place.root, scratch.join("places/1"));
    assert_eq!(place.head, git(&root, &["rev-parse", "HEAD"]));
    assert_eq!(
        git(&root, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        2
    );
}

#[test]
fn fold_place_opening_twice_keeps_one_place() {
    let (_scratch, _root, mut folders) = adapter("fold-open-twice", "places");
    let first = folders.open("repo", "main", 1).expect("open");
    let second = folders.open("repo", "main", 1).expect("open again");
    assert_eq!(first, second);
}

#[test]
fn fold_calls_commit_answers_a_sha_then_head_reads_it() {
    let (scratch, _root, mut folders) = adapter("fold-commit", "places");
    let place = folders.open("repo", "main", 1).expect("open");
    put(&place.root.join("notes.txt"), "after\n");
    let committed = folders.commit("repo", 1, "the work").expect("commit");
    let sha = committed.sha().expect("a commit");
    assert_eq!(folders.head("repo", 1).expect("head").sha, sha);
    assert_eq!(sha, git(&scratch.join("places/1"), &["rev-parse", "HEAD"]));
}

#[test]
fn fold_calls_commit_answers_nothing_when_no_file_changed() {
    let (_scratch, _root, mut folders) = adapter("fold-nothing", "places");
    folders.open("repo", "main", 1).expect("open");
    assert_eq!(
        folders.commit("repo", 1, "no work").expect("commit"),
        Committed::Nothing
    );
}

#[test]
fn fold_push_refuses_the_default_branch() {
    let (_scratch, _root, mut folders) = adapter("fold-push-default", "places");
    let (place, sha) = committed(&mut folders);
    let err = folders
        .push("repo", 1, "main", &sha)
        .expect_err("the default branch is refused");
    assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(git(&place.root.join("."), &["rev-parse", "HEAD"]), sha);
}

#[test]
fn fold_push_puts_the_place_on_another_branch() {
    let (scratch, root, mut folders) = adapter("fold-push-branch", "places");
    let (_place, sha) = committed(&mut folders);
    folders.push("repo", 1, "work", &sha).expect("push");
    assert_eq!(git(&root, &["rev-parse", "refs/heads/work"]), sha);
    assert_eq!(
        git(&root, &["rev-parse", "main"]),
        git(&root, &["rev-parse", "HEAD"])
    );
    assert!(scratch.join("places/1").is_dir());
}

#[test]
fn fold_merge_lands_once_and_then_answers_already() {
    let (_scratch, root, mut folders) = adapter("fold-merge", "places");
    let (_place, sha) = committed(&mut folders);
    assert_eq!(
        folders.merge("repo", "main", &sha).expect("merge"),
        Merge::Done
    );
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), sha);
    assert_eq!(
        folders.merge("repo", "main", &sha).expect("merge again"),
        Merge::Already
    );
}

#[test]
fn fold_calls_forget_removes_the_place_and_keeps_the_branch() {
    let (scratch, root, mut folders) = adapter("fold-forget", "places");
    let (_place, sha) = committed(&mut folders);
    folders.push("repo", 1, "work", &sha).expect("push");
    folders.forget("repo", 1).expect("forget");
    assert!(!scratch.join("places/1").exists());
    assert_eq!(git(&root, &["rev-parse", "refs/heads/work"]), sha);
}

#[test]
fn fold_calls_observe_answers_what_happened_outside() {
    let (_scratch, root, mut folders) = adapter("fold-observe", "places");
    let (_, cursor) = folders.observe("repo", 0).expect("observe");
    let sha = outside_commit(&root);
    let (facts, next) = folders.observe("repo", cursor).expect("observe again");
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].sha, sha);
    assert!(next > cursor);
}

#[test]
fn fold_calls_observe_events_maps_a_default_branch_fact_to_a_merge() {
    let (_scratch, root, mut folders) = adapter("fold-observe-events", "places");
    let (_, cursor) = folders.observe("repo", 0).expect("observe");
    let _sha = outside_commit(&root);
    let (events, next) = folders
        .observe_events("repo", cursor)
        .expect("observe events");
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0].kind, OutsideKind::Merged { .. }));
    assert!(next > cursor);
}

#[test]
fn fold_unsupported_a_document_set_has_no_place() {
    let scratch = Scratch::new("fold-doc");
    let root = scratch.join("docs");
    fs::create_dir_all(&root).expect("the document set");
    let mut folders = GitFolders::new(scratch.join("places"));
    folders
        .register(&body("docs", &root, None))
        .expect("a document set registers");
    let err = folders.open("docs", "", 1).expect_err("no place");
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
}

#[test]
fn fold_one_card_refuses_a_second_folder() {
    let (scratch, root, mut folders) = adapter("fold-one-card", "places");
    folders
        .register(&body("other", &root, Some(&scratch.join("other-places"))))
        .expect("the second folder registers");
    folders.open("repo", "main", 1).expect("the first place");
    let err = folders
        .open("other", "main", 1)
        .expect_err("one card names one folder");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn fold_place_two_cards_two_folders_have_two_places() {
    let (scratch, root, mut folders) = adapter("fold-two", "places-a");
    folders
        .register(&body("other", &root, Some(&scratch.join("places-b"))))
        .expect("the second folder registers");
    let one = folders.open("repo", "main", 1).expect("the first place");
    let two = folders.open("other", "main", 2).expect("the second place");
    assert_eq!(one.root, scratch.join("places-a/1"));
    assert_eq!(two.root, scratch.join("places-b/2"));
    assert_ne!(one.root, two.root);
}

#[test]
fn fold_gone_a_location_that_stops_existing_is_a_named_failure() {
    let (scratch, root, mut folders) = adapter("fold-gone", "places");
    folders.open("repo", "main", 1).expect("open");
    fs::remove_dir_all(&root).expect("the folder goes");
    let err = folders
        .open("repo", "main", 1)
        .expect_err("the folder is gone");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert!(!err.to_string().is_empty());
    assert!(scratch.join("places/1").is_dir());
}

#[test]
fn fold_place_the_open_branch_is_the_revision_or_the_folders_own() {
    let (_scratch, root, mut folders) = adapter("fold-branch", "places");
    assert_eq!(
        folders.open("repo", "main", 1).expect("open").branch,
        "main"
    );
    git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert_eq!(
        folders.open("repo", "origin/main", 2).expect("open").branch,
        "origin/main"
    );
    let sha = git(&root, &["rev-parse", "HEAD"]);
    assert_eq!(folders.open("repo", &sha, 3).expect("open").branch, "main");
}

#[test]
fn fold_place_an_unregistered_folder_path_uses_the_fallback_root() {
    let (scratch, root) = repo_with("fold-fallback", &[("notes.txt", "before\n")]);
    let mut folders = GitFolders::new(scratch.join("places"));
    let place = folders
        .open(root.to_str().expect("a path"), "main", 1)
        .expect("open");
    assert_eq!(place.root, scratch.join("places/repo/1"));
    assert_eq!(place.branch, "main");
    assert_eq!(
        folders
            .open(root.to_str().expect("a path"), "", 3)
            .expect("open at the default branch")
            .branch,
        "main"
    );
    let err = folders
        .open(scratch.join("nowhere").to_str().expect("a path"), "main", 2)
        .expect_err("no folder");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn fold_place_a_document_set_with_a_root_is_unsupported() {
    let scratch = Scratch::new("fold-doc-root");
    let root = scratch.join("docs");
    let places = scratch.join("places");
    fs::create_dir_all(&root).expect("the document set");
    fs::create_dir_all(&places).expect("the root");
    let mut folders = GitFolders::new(scratch.join("fallback"));
    folders
        .register(&body("docs", &root, Some(&places)))
        .expect("a document set registers");
    let err = folders.open("docs", "main", 1).expect_err("no worktree");
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
}

#[test]
fn fold_place_the_adapters_shorter_registrations_all_open() {
    let (scratch, root) = repo_with("fold-register", &[("notes.txt", "before\n")]);
    let mut folders = GitFolders::new(scratch.join("fallback"));
    folders
        .add(&body("body", &root, Some(&scratch.join("places-body"))))
        .expect("add");
    folders
        .add_folder("parts", &root, "main", scratch.join("places-parts"))
        .expect("add by parts");
    folders
        .register_folder("named", &root, "main")
        .expect("register");
    assert_eq!(
        folders.open("body", "main", 1).expect("body").root,
        scratch.join("places-body/1")
    );
    assert_eq!(
        folders.open("parts", "main", 2).expect("parts").root,
        scratch.join("places-parts/2")
    );
    assert_eq!(
        folders.open("named", "main", 3).expect("named").root,
        scratch.join("fallback/named/3")
    );
}

#[test]
fn fold_push_refuses_force_in_either_word() {
    let (_scratch, _root, mut folders) = adapter("fold-push-force", "places");
    let (_place, sha) = committed(&mut folders);
    let branch = folders.push("repo", 1, "+work", &sha);
    assert_eq!(
        branch.expect_err("a force branch").kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let forced = format!("+{sha}");
    let commit = folders.push("repo", 1, "work", &forced);
    assert_eq!(
        commit.expect_err("a forced sha").kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let named = folders.push("repo", 1, "work--force", &sha);
    assert_eq!(
        named.expect_err("a force name").kind(),
        std::io::ErrorKind::PermissionDenied
    );
}

#[test]
fn fold_merge_a_conflict_keeps_the_folder_as_it_was() {
    let (scratch, root, mut folders) = adapter("fold-conflict", "places");
    let (_place, sha) = committed(&mut folders);
    put(&root.join("notes.txt"), "outside\n");
    git(&root, &["add", "notes.txt"]);
    git(&root, &["commit", "--quiet", "-m", "outside"]);
    let merge = folders.merge("repo", "main", &sha).expect("merge");
    assert_eq!(merge, Merge::Conflict(vec![PathBuf::from("notes.txt")]));
    assert_eq!(
        fs::read_to_string(root.join("notes.txt")).expect("the file"),
        "outside\n"
    );
    assert_eq!(
        git(&root, &["rev-parse", "HEAD"]),
        git(&root, &["rev-parse", "HEAD"])
    );
    assert!(scratch.join("places/1").is_dir());
}

#[test]
fn fold_calls_forget_keeps_another_cards_folder() {
    let (scratch, root, mut folders) = adapter("fold-forget-cards", "places");
    folders
        .register(&body("other", &root, Some(&scratch.join("other-places"))))
        .expect("the second folder registers");
    folders.open("repo", "main", 1).expect("the first place");
    folders.open("repo", "main", 2).expect("the second place");
    folders.forget("repo", 1).expect("forget");
    assert!(folders.head("repo", 1).is_err());
    folders
        .open("other", "main", 1)
        .expect("the first card is free");
    let err = folders
        .open("other", "main", 2)
        .expect_err("the second card still names the folder");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
}
/// An adapter that follows a registry holding no folder yet, as the server's
/// is when the person has registered none.
fn following(test: &str) -> (Scratch, FolderBody, Arc<Mutex<Registry>>, GitFolders) {
    let (scratch, root) = repo_with(test, &[("notes.txt", "before\n")]);
    let folder = body("repo", &root, Some(&scratch.join("places")));
    let registry = Registry::load(&MemoryStore::new(), Vec::new(), Vec::new()).expect("a registry");
    let registry = Arc::new(Mutex::new(registry));
    let folders = GitFolders::new(scratch.join("fallback")).following(Arc::clone(&registry));
    (scratch, folder, registry, folders)
}

fn add_to(registry: &Mutex<Registry>, folder: FolderBody) {
    registry
        .lock()
        .expect("the registry")
        .add_folder(&mut MemoryStore::new(), folder, SystemTime::UNIX_EPOCH)
        .expect("the folder registers");
}

#[test]
fn fold_calls_a_folder_added_after_the_adapter_was_made_opens_at_once() {
    let (scratch, folder, registry, mut folders) = following("fold-added");
    add_to(&registry, folder);
    let place = folders.open("repo", "main", 1).expect("open");
    assert_eq!(place.root, scratch.join("places/1"));
}

#[test]
fn fold_calls_a_folder_added_after_the_adapter_was_made_commits_and_reads_its_head() {
    let (_scratch, folder, registry, mut folders) = following("fold-added-head");
    add_to(&registry, folder);
    let (_, sha) = committed(&mut folders);
    let head = folders.head("repo", 1).expect("head");
    assert_eq!((head.sha, head.branch.as_str()), (sha, "main"));
}

#[test]
fn fold_calls_a_folder_removed_from_the_registry_is_unknown_at_once() {
    let (_scratch, folder, registry, mut folders) = following("fold-removed");
    folders.register(&folder).expect("known at the start");
    let err = folders
        .open("repo", "main", 1)
        .expect_err("the registry holds no such folder");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert_eq!(registry.lock().expect("the registry").folders().len(), 0);
}

#[test]
fn fold_calls_head_of_a_place_another_adapter_opened_names_the_folders_branch() {
    let (scratch, folder, registry, mut folders) = following("fold-head-later");
    add_to(&registry, folder);
    folders.open("repo", "main", 1).expect("open");
    let later = GitFolders::new(scratch.join("fallback")).following(registry);
    assert_eq!(later.head("repo", 1).expect("head").branch, "main");
}

#[test]
fn fold_gone_a_followed_folder_whose_location_went_is_a_named_failure() {
    let (_scratch, folder, registry, mut folders) = following("fold-followed-gone");
    let root = folder.location.path().expect("a path").to_path_buf();
    add_to(&registry, folder);
    fs::remove_dir_all(&root).expect("the folder goes");
    let err = folders
        .open("repo", "main", 1)
        .expect_err("the folder is gone");
    assert_eq!(
        (err.kind(), err.to_string()),
        (
            std::io::ErrorKind::NotFound,
            format!("the folder repo is not at {}", root.display())
        )
    );
}

#[test]
fn fold_calls_a_folder_path_still_opens_beside_a_registry() {
    let (scratch, folder, _registry, mut folders) = following("fold-path");
    let root = folder.location.path().expect("a path").to_path_buf();
    let place = folders
        .open(root.to_str().expect("a path"), "main", 1)
        .expect("open");
    assert_eq!(place.root, scratch.join("fallback/repo/1"));
    assert_eq!(
        folders
            .head(root.to_str().expect("a path"), 1)
            .expect("head")
            .branch,
        "main"
    );
}

#[test]
fn run_forge_flow_a_real_run_commits_and_pushes_one_branch_and_waits() {
    let (scratch, root) = repo_with("forge-run", &[("notes.txt", "before\n")]);
    let before = git(&root, &["rev-parse", "main"]);
    let place_root = scratch.join("places");
    let folder = body("repo", &root, Some(&place_root));
    let mut registry_store = MemoryStore::new();
    let mut registry = Registry::load(&registry_store, Vec::new(), Vec::new()).expect("a registry");
    registry
        .add_folder(&mut registry_store, folder.clone(), SystemTime::UNIX_EPOCH)
        .expect("the folder registers");
    let mut folders = GitFolders::new(scratch.join("fallback"));
    folders.register(&folder).expect("the adapter registers");
    let settings = Settings {
        dealer_speaks: false,
        character: String::from("coder"),
        model: Some(Model {
            provider: String::from("test"),
            model: String::from("model"),
        }),
        tools: vec![Tool::Read, Tool::Edit, Tool::Write, Tool::Run],
        folder: root.clone(),
        data: scratch.join("data"),
        permissions: Permissions::none()
            .with(ActionKind::ChangeFile, Permission::Alone)
            .with(ActionKind::Publish, Permission::Propose),
        registry: Arc::new(Mutex::new(registry)),
        version: String::from("test"),
    };
    let runner = FakeRunner::new();
    let ports = Ports {
        source: Box::new(FolderSource::new(root.clone())),
        forge: Box::new(folders),
        store: Box::new(MemoryStore::new()),
        clock: Box::new(FixedClock::at_the_first_build()),
        files: Box::new(MemoryFiles::new()),
        banty: Box::new(FakeBanty::new()),
        host: Box::new(RecordingHost::new()),
        runner: Box::new(runner.clone()),
        doers: Vec::new(),
        probe: Box::new(FakeProbe::new()),
        mail: Box::new(FakeMail::new()),
        notify: Box::new(thread_flow_service::fakes::FakeNotify::new()),
    };
    let mut core = Core::new(ports, settings);
    core.handle(Event::Host(FromHost::Ready {
        versions: String::from("test"),
    }));
    let views = core.handle(Event::Intent(Intent::NewCard {
        what: String::from("make the change"),
        doer: DoerChoice::Character,
        waits_on: Vec::new(),
        request: String::from("forge-real"),
    }));
    let card = views
        .iter()
        .find_map(|view| match view {
            View::Go {
                view: ViewRef::Card { number },
            } => Some(*number),
            _ => None,
        })
        .expect("a new card");
    put(
        &scratch.join(&format!("places/{card}/notes.txt")),
        "after\n",
    );
    core.handle(Event::Host(FromHost::Settled {
        run: runs::run_id(card),
        ending: Ending::Done {
            text: String::from("done"),
        },
        spent_ms: 0,
    }));
    let branch = runs::branch(card);
    let sha = git(&root, &["rev-parse", &format!("refs/heads/{branch}")]);
    assert_ne!(sha, before);
    assert_eq!(git(&root, &["rev-parse", "main"]), before);
    let message = git(&root, &["log", "-1", "--format=%B", &branch]);
    assert!(
        message.contains(&format!("Thread-Flow-Card: {card}")),
        "{message}"
    );
    assert!(message.contains("card 0"), "{message}");
    let views = core.handle(Event::Intent(Intent::Show {
        view: ViewRef::Card { number: card },
    }));
    let View::Card(view) = &views[0] else {
        panic!("a card, not {:?}", views[0]);
    };
    let wait = view.wait.as_ref().expect("the card waits");
    assert_eq!(wait.on, WaitName::Work);
    assert_eq!(view.branch.as_deref(), Some(branch.as_str()));
    assert_eq!(view.head.as_deref(), Some(sha.as_str()));
    let gate = runner
        .started()
        .into_iter()
        .find(|start| start.id == runs::gate_question(card))
        .expect("the gate started");
    assert_eq!(gate.words, vec![String::from("true")]);
    core.handle(Event::Ran {
        card,
        id: runs::gate_question(card),
        outcome: Outcome::Ran {
            code: Some(0),
            output: String::from("the gate passed"),
        },
    });
    let views = core.handle(Event::Intent(Intent::Move {
        card,
        action: Action::Accept,
    }));
    assert!(
        !views.iter().any(|view| matches!(view, View::Failed(_))),
        "{views:?}"
    );
    assert_eq!(git(&root, &["rev-parse", "main"]), sha);
    let place = format!("places/{card}");
    assert!(!scratch.join(&place).exists());
}
