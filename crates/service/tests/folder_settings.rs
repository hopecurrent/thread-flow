// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The Settings operation on a folder's scripts (`specs/06-resources.md`,
//! `SET-intent`, `SET-refused`, `FOLD-scripts`): the gate and local scripts a
//! folder is set to from outside, with every limit `TASK-scripts` states, and
//! the run of a folder's local script in a card's place (`FOLD-scripts`).
//!
//! Every folder is made in a scratch folder under the temporary directory.

mod common;

use common::{Kit, Scratch, at, folder_kit};
use rstest::rstest;
use serde_json::json;
use std::fs;
use thread_flow_domain::resource::{Kind, Resource, Source};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Outcome, Question};
use thread_flow_ports::{Location, Store};
use thread_flow_protocol::{DoerChoice, Intent, ScriptKindName, ScriptView, SettingsOp};
use thread_flow_service::fakes::Started;
use thread_flow_service::fakes::{FakeMail, FakeProbe};
use thread_flow_service::resources::{Folder, FolderScript, MergePolicy, Registry};
use thread_flow_service::weaves::NotWired;

/// A registry and its store, over a scratch folder that holds a folder to
/// set scripts on and a place root beside it.
struct Desk {
    scratch: Scratch,
    registry: Registry,
    store: MemoryStore,
}

impl Desk {
    fn empty(test: &str) -> Desk {
        let scratch = Scratch::new(test);
        fs::create_dir_all(scratch.join("repo")).expect("the folder");
        fs::create_dir_all(scratch.join("places")).expect("the place root");
        Desk {
            scratch,
            registry: Registry::new(Vec::new(), Vec::new()),
            store: MemoryStore::new(),
        }
    }

    /// A desk whose registry holds the folder `repo`, with a gate and a place
    /// root, kept as a resource in its store.
    fn with_the_repo(test: &str) -> Desk {
        let mut desk = Desk::empty(test);
        let folder = Folder::new(
            "repo",
            "Repo",
            Location::local(desk.scratch.join("repo")),
            None,
            "main",
            vec![String::from("stol"), String::from("check")],
            Some(Location::local(desk.scratch.join("places"))),
            MergePolicy::Person,
            Source::User,
        )
        .expect("a folder");
        desk.registry
            .add_folder(&mut desk.store, folder, at())
            .expect("the folder registers");
        desk
    }

    fn apply(&mut self, op: SettingsOp) -> Result<(), String> {
        thread_flow_service::settings::apply(
            &mut self.registry,
            &mut self.store,
            &FakeProbe::new(),
            &FakeMail::new(),
            &NotWired,
            op,
            at(),
        )
    }

    fn folders(&self) -> Vec<Folder> {
        self.registry.folders().to_vec()
    }

    fn rows(&self) -> Vec<Resource> {
        self.store.resources(Kind::Folder).expect("rows")
    }
}

/// A script of `kind` whose command line is `line`, split at each space.
fn script(name: &str, kind: ScriptKindName, line: &str) -> ScriptView {
    ScriptView {
        name: name.to_owned(),
        kind,
        words: line.split(' ').map(str::to_owned).collect(),
    }
}

fn local(name: &str, line: &str) -> ScriptView {
    script(name, ScriptKindName::Local, line)
}

/// The operation that gives `repo` the gate `stol test` and `scripts`.
fn set_scripts(scripts: Vec<ScriptView>) -> SettingsOp {
    SettingsOp::SetFolderScripts {
        id: String::from("repo"),
        gate: vec![String::from("stol"), String::from("test")],
        scripts,
    }
}

/// The weaver's two scripts: `check` and `test`.
fn check_and_test() -> Vec<ScriptView> {
    vec![local("check", "stol check"), local("test", "stol test")]
}

fn settings(op: SettingsOp) -> Intent {
    Intent::Settings { op }
}

// ------------------------------------------------- a folder's scripts

#[test]
fn fold_scripts_setting_a_folders_scripts_puts_them_in_place_of_the_ones_it_had() {
    let mut desk = Desk::with_the_repo("scripts-set");
    desk.apply(set_scripts(vec![local("lint", "stol lint")]))
        .expect("the first set");

    desk.apply(set_scripts(check_and_test())).expect("set");

    assert_eq!(
        desk.folders()[0].scripts,
        [
            FolderScript {
                name: String::from("check"),
                words: vec![String::from("stol"), String::from("check")],
            },
            FolderScript {
                name: String::from("test"),
                words: vec![String::from("stol"), String::from("test")],
            },
        ]
    );
}

#[test]
fn fold_scripts_setting_a_folders_scripts_puts_the_gate_in_place_of_the_one_it_had() {
    let mut desk = Desk::with_the_repo("scripts-gate");

    desk.apply(set_scripts(Vec::new())).expect("set");

    assert_eq!(desk.folders()[0].gate, ["stol", "test"]);
}

#[test]
fn fold_scripts_a_folders_scripts_are_kept_in_its_resource() {
    let mut desk = Desk::with_the_repo("scripts-kept");

    desk.apply(set_scripts(check_and_test())).expect("set");

    let kept = Folder::from_json(&String::from_utf8(desk.rows().remove(0).body).expect("text"));
    assert_eq!(kept, Ok(desk.folders().remove(0)));
}

#[test]
fn fold_body_a_folder_with_no_script_keeps_no_scripts_in_its_body() {
    let desk = Desk::with_the_repo("scripts-none");

    let body = String::from_utf8(desk.rows().remove(0).body).expect("text");

    assert!(!body.contains("\"scripts\""), "{body}");
}

#[test]
fn fold_scripts_a_folder_holds_nineteen_local_scripts_beside_its_gate() {
    let mut desk = Desk::with_the_repo("scripts-most");
    let nineteen = (0..19).map(|n| local(&format!("s{n}"), "true")).collect();

    desk.apply(set_scripts(nineteen)).expect("set");

    assert_eq!(desk.folders()[0].scripts.len(), 19);
}

fn twenty() -> Vec<ScriptView> {
    (0..20).map(|n| local(&format!("s{n}"), "true")).collect()
}

fn thirty_three_words() -> Vec<ScriptView> {
    vec![ScriptView {
        words: vec![String::from("word"); 33],
        ..local("check", "true")
    }]
}

fn no_word() -> Vec<ScriptView> {
    vec![ScriptView {
        words: Vec::new(),
        ..local("check", "true")
    }]
}

fn a_long_word() -> Vec<ScriptView> {
    vec![local("check", &"w".repeat(1_001))]
}

fn a_control_character() -> Vec<ScriptView> {
    vec![local("check", "stol\u{7}")]
}

fn a_long_name() -> Vec<ScriptView> {
    vec![local(&"n".repeat(41), "true")]
}

fn a_capital_in_the_name() -> Vec<ScriptView> {
    vec![local("Check", "true")]
}

fn no_name() -> Vec<ScriptView> {
    vec![local("", "true")]
}

fn one_name_twice() -> Vec<ScriptView> {
    vec![local("check", "true"), local("check", "stol check")]
}

fn a_script_named_gate() -> Vec<ScriptView> {
    vec![local("gate", "true")]
}

fn a_build_script() -> Vec<ScriptView> {
    vec![script("all", ScriptKindName::Build, "stol test")]
}

#[rstest]
#[case::twenty_scripts_beside_the_gate(twenty, "a folder holds at most 20 scripts with its gate")]
#[case::a_command_line_over_32_words(
    thirty_three_words,
    "the folder's script check: a command line has 1 to 32 words"
)]
#[case::a_command_line_with_no_word(
    no_word,
    "the folder's script check: a command line has 1 to 32 words"
)]
#[case::a_word_over_1000_bytes(
    a_long_word,
    "the folder's script check: a word is 1 to 1000 bytes with no control character"
)]
#[case::a_word_with_a_control_character(
    a_control_character,
    "the folder's script check: a word is 1 to 1000 bytes with no control character"
)]
#[case::a_name_over_40_bytes(a_long_name, "a script's name is 1 to 40 lowercase letters")]
#[case::a_name_with_a_capital(
    a_capital_in_the_name,
    "a script's name is 1 to 40 lowercase letters"
)]
#[case::an_empty_name(no_name, "a script's name is 1 to 40 lowercase letters")]
#[case::two_scripts_with_one_name(
    one_name_twice,
    "the folder's scripts: two scripts are named check"
)]
#[case::a_script_with_the_gates_name(
    a_script_named_gate,
    "the folder's scripts: two scripts are named gate"
)]
#[case::a_build_script_beside_the_gate(
    a_build_script,
    "the script all is a build script, and a folder's one build script is its gate"
)]
fn task_scripts_a_folders_scripts_that_break_a_limit_are_refused_in_words_and_change_nothing(
    #[case] scripts: fn() -> Vec<ScriptView>,
    #[case] words: &str,
) {
    let mut desk = Desk::with_the_repo("scripts-refused");
    let before = (desk.folders(), desk.rows());

    let refusal = desk.apply(set_scripts(scripts())).expect_err("a refusal");

    assert!(refusal.contains(words), "{refusal}");
    assert_eq!((desk.folders(), desk.rows()), before);
}

#[test]
fn fold_validate_a_gate_with_no_word_is_refused_and_the_folder_keeps_its_gate() {
    let mut desk = Desk::with_the_repo("scripts-no-gate");

    let refusal = desk.apply(SettingsOp::SetFolderScripts {
        id: String::from("repo"),
        gate: Vec::new(),
        scripts: check_and_test(),
    });

    let words = refusal.expect_err("a refusal");
    assert!(words.contains("the folder names no gate"), "{words}");
    assert_eq!(desk.folders()[0].gate, ["stol", "check"]);
}

#[test]
fn set_refused_setting_the_scripts_of_a_folder_that_is_not_there_is_refused() {
    let mut desk = Desk::empty("scripts-absent");

    let refusal = desk.apply(set_scripts(check_and_test()));

    assert_eq!(refusal, Err(String::from("there is no folder repo")));
}

/// A core over the folder `repo`, kept in the core's own store as a folder
/// a person added, with the fake folder port still knowing it.
fn kit_with_the_repo_kept(test: &str) -> (Scratch, Kit) {
    let (scratch, mut kit) = folder_kit(test, &["stol", "check"]);
    let folder = Folder::new(
        "repo",
        "Repo",
        Location::local(scratch.join("repo")),
        None,
        "main",
        vec![String::from("stol"), String::from("check")],
        Some(Location::local(scratch.join("places"))),
        MergePolicy::Person,
        Source::User,
    )
    .expect("a folder");
    let resource = Resource::new(
        Kind::Folder,
        "repo",
        "Repo",
        Source::User,
        folder.to_json().expect("json").into_bytes(),
        at(),
    )
    .expect("a resource");
    kit.store
        .keep_resource(&resource)
        .expect("the folder is kept");
    (scratch, kit)
}

/// A character's card at work in its place in `repo`, whose folder holds the
/// scripts `check` and `test`.
fn at_work_in_the_folder(test: &str) -> (Scratch, Kit, u64) {
    let (scratch, mut kit) = kit_with_the_repo_kept(test);
    kit.intent(settings(set_scripts(check_and_test())));
    let card = kit.new_card("write the weave", DoerChoice::Character, &[]);
    assert_eq!(
        kit.permit(card, "run", json!({ "name": "check" })),
        Outcome::Allowed
    );
    (scratch, kit, card)
}

fn run(name: &str) -> Question {
    Question::RunScript {
        name: name.to_owned(),
    }
}

#[test]
fn fold_scripts_a_run_in_a_cards_place_starts_its_folders_local_script_by_name() {
    let (_scratch, mut kit, card) = at_work_in_the_folder("folder-settings-run");

    let (id, _) = kit.ask_and_wait(card, run("check"));

    let started = kit.runner.started();
    assert_eq!(started.len(), 1);
    assert_eq!(
        (started[0].card, started[0].id, started[0].words.clone()),
        (card, id, vec![String::from("stol"), String::from("check")])
    );
}

#[test]
fn fold_scripts_a_cards_own_script_is_found_before_its_folders() {
    let (_scratch, mut kit, card) = at_work_in_the_folder("folder-settings-own");
    kit.intent(Intent::SetScripts {
        card,
        scripts: vec![local("check", "bash check.sh")],
    });

    kit.ask_and_wait(card, run("check"));

    let started: Vec<Started> = kit.runner.started();
    assert_eq!(started[0].words, ["bash", "check.sh"]);
}

#[test]
fn fold_scripts_a_name_no_script_holds_is_refused_with_the_folders_scripts_named() {
    let (_scratch, mut kit, card) = at_work_in_the_folder("folder-settings-unknown");

    let outcome = kit.ask(card, run("lint"));

    assert_eq!(
        outcome,
        Outcome::Refused {
            reason: String::from("the card's scripts are: check, test"),
        }
    );
}

#[test]
fn run_forge_flow_the_folders_gate_is_not_a_script_the_character_may_run() {
    let (_scratch, mut kit, card) = at_work_in_the_folder("folder-settings-gate");

    let outcome = kit.ask(card, run("gate"));

    assert_eq!(
        outcome,
        Outcome::Refused {
            reason: String::from("the card's scripts are: check, test"),
        }
    );
}
