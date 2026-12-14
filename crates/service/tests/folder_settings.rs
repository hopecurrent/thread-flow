// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The Settings operations on a folder (`specs/06-resources.md`,
//! `SET-intent`, `SET-refused`, `FOLD-body`, `FOLD-validate`, `FOLD-remove`):
//! add and remove, what the registry and the store then hold, the refusal
//! while a card has a place in the folder, the folder rows the Settings
//! view holds (`SET-view`), and a folder's gate and local scripts set from
//! outside, with every limit `TASK-scripts` states (`FOLD-scripts`).
//!
//! Every folder is made in a scratch folder under the temporary directory.

mod common;

use common::{Kit, Scratch, at, code_card, failure, folder_kit};
use rstest::rstest;
use serde_json::json;
use std::fs;
use std::time::Duration;
use thread_flow_domain::resource::{Kind, Resource, Source};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Outcome, Question};
use thread_flow_ports::{Location, Store};
use thread_flow_protocol::{
    DoerChoice, ErrorKind, FolderInput, FolderRow, Intent, ScriptKindName, ScriptView, SettingsOp,
    View,
};
use thread_flow_service::fakes::Started;
use thread_flow_service::fakes::{FakeMail, FakeProbe};
use thread_flow_service::resources::{Folder, FolderScript, MergePolicy, Registry};
use thread_flow_service::weaves::NotWired;

/// A registry and its store, over a scratch folder that holds a folder to
/// add and a place root beside it.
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

    fn with_the_repo(test: &str) -> Desk {
        let mut desk = Desk::empty(test);
        let input = desk.input();
        desk.apply(add(input)).expect("add");
        desk
    }

    /// The folder `repo` as a person adds it, with a gate and a place root.
    fn input(&self) -> FolderInput {
        FolderInput {
            id: String::from("repo"),
            name: String::from("Repo"),
            path: self.scratch.join("repo").display().to_string(),
            branch: String::from("main"),
            gate: vec![String::from("stol"), String::from("check")],
            place_root: Some(self.scratch.join("places").display().to_string()),
        }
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

fn add(folder: FolderInput) -> SettingsOp {
    SettingsOp::AddFolder { folder }
}

fn remove(id: &str) -> SettingsOp {
    SettingsOp::RemoveFolder { id: id.to_owned() }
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

fn answered_with_settings(views: &[View]) -> bool {
    views.iter().any(|view| matches!(view, View::Settings(_)))
}

/// The folder rows of the Settings view among `views`.
fn folder_rows_of(views: Vec<View>) -> Vec<FolderRow> {
    views
        .into_iter()
        .find_map(|view| match view {
            View::Settings(settings) => Some(settings.folders),
            _ => None,
        })
        .expect("the Settings view")
}

/// A second folder under `scratch`, with no place root.
fn second(scratch: &Scratch) -> FolderInput {
    fs::create_dir_all(scratch.join("second")).expect("the folder");
    FolderInput {
        id: String::from("second"),
        name: String::from("Another"),
        path: scratch.join("second").display().to_string(),
        branch: String::from("trunk"),
        gate: vec![String::from("stol"), String::from("check")],
        place_root: None,
    }
}

#[test]
fn set_intent_an_added_folder_is_in_the_registry_with_its_gate_and_place_root() {
    let desk = Desk::with_the_repo("add");

    let folders = desk.folders();

    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].id, "repo");
    assert_eq!(folders[0].name, "Repo");
    assert_eq!(
        folders[0].location,
        Location::local(desk.scratch.join("repo"))
    );
    assert_eq!(folders[0].branch, "main");
    assert_eq!(folders[0].gate, ["stol", "check"]);
    assert_eq!(
        folders[0].place_root,
        Some(Location::local(desk.scratch.join("places")))
    );
}

#[test]
fn fold_body_an_added_folder_takes_the_defaults_for_what_the_person_did_not_say() {
    let desk = Desk::with_the_repo("defaults");

    let folders = desk.folders();

    assert_eq!(folders[0].remote, None);
    assert_eq!(folders[0].merge, MergePolicy::Person);
    assert_eq!(folders[0].patience, Duration::from_secs(86_400));
    assert_eq!(folders[0].source, Source::User);
}

#[test]
fn fold_body_a_folder_added_with_no_place_root_holds_none() {
    let mut desk = Desk::empty("no-place-root");
    let input = FolderInput {
        place_root: None,
        ..desk.input()
    };

    desk.apply(add(input)).expect("add");

    assert_eq!(desk.folders()[0].place_root, None);
}

#[test]
fn set_intent_an_added_folder_is_kept_as_a_resource() {
    let desk = Desk::with_the_repo("kept");

    let rows = desk.rows();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "repo");
    assert_eq!(rows[0].name, "Repo");
    assert_eq!(
        rows[0].body,
        desk.folders()[0].to_json().expect("json").into_bytes()
    );
}

fn with_id(input: FolderInput, _: &Scratch) -> FolderInput {
    FolderInput {
        id: String::from("Repo!"),
        ..input
    }
}

fn with_no_name(input: FolderInput, _: &Scratch) -> FolderInput {
    FolderInput {
        name: String::from("  "),
        ..input
    }
}

fn with_no_such_path(input: FolderInput, scratch: &Scratch) -> FolderInput {
    FolderInput {
        path: scratch.join("absent").display().to_string(),
        ..input
    }
}

fn with_no_branch(input: FolderInput, _: &Scratch) -> FolderInput {
    FolderInput {
        branch: String::new(),
        ..input
    }
}

fn with_no_gate(input: FolderInput, _: &Scratch) -> FolderInput {
    FolderInput {
        gate: Vec::new(),
        ..input
    }
}

fn with_a_long_gate(input: FolderInput, _: &Scratch) -> FolderInput {
    FolderInput {
        gate: vec![String::from("word"); 33],
        ..input
    }
}

fn with_an_empty_gate_word(input: FolderInput, _: &Scratch) -> FolderInput {
    FolderInput {
        gate: vec![String::from("stol"), String::new()],
        ..input
    }
}

fn with_the_place_root_inside(input: FolderInput, scratch: &Scratch) -> FolderInput {
    FolderInput {
        place_root: Some(scratch.join("repo/places").display().to_string()),
        ..input
    }
}

#[rstest]
#[case::an_id_that_is_no_resource_id(with_id, "the id \"Repo!\" is not 1 to 64")]
#[case::an_empty_name(with_no_name, "the name \"  \" is empty")]
#[case::a_location_that_is_not_there(with_no_such_path, "is not a folder that exists")]
#[case::no_default_branch(with_no_branch, "a folder's default branch is empty")]
#[case::no_gate(with_no_gate, "the gate words: a command line has 1 to 32 words")]
#[case::a_gate_over_32_words(with_a_long_gate, "the gate words: a command line has 1 to 32 words")]
#[case::an_empty_gate_word(with_an_empty_gate_word, "the gate words: a word is 1 to 1000 bytes")]
#[case::a_place_root_inside_the_folder(with_the_place_root_inside, "is inside the folder")]
fn fold_validate_a_folder_that_does_not_fit_is_refused_in_words_and_changes_nothing(
    #[case] broken: fn(FolderInput, &Scratch) -> FolderInput,
    #[case] words: &str,
) {
    let mut desk = Desk::empty("refused");
    let input = broken(desk.input(), &desk.scratch);

    let refusal = desk.apply(add(input)).expect_err("a refusal");

    assert!(refusal.contains(words), "{refusal}");
    assert_eq!(desk.folders(), []);
    assert_eq!(desk.rows(), []);
}

#[test]
fn set_refused_a_folder_whose_id_is_taken_is_refused_and_changes_nothing() {
    let mut desk = Desk::with_the_repo("twice");
    let again = FolderInput {
        name: String::from("Another"),
        ..desk.input()
    };

    let refusal = desk.apply(add(again));

    assert_eq!(
        refusal,
        Err(String::from("the folder repo is already known"))
    );
    assert_eq!(desk.rows().len(), 1);
}

#[test]
fn set_refused_a_folder_whose_name_is_taken_is_refused_and_changes_nothing() {
    let mut desk = Desk::with_the_repo("name-taken");
    let again = FolderInput {
        id: String::from("other"),
        ..desk.input()
    };

    let refusal = desk.apply(add(again));

    assert_eq!(
        refusal,
        Err(String::from("the folder name \"Repo\" is already taken"))
    );
    assert_eq!(desk.rows().len(), 1);
}

#[test]
fn set_intent_a_removed_folder_leaves_the_registry_and_the_store() {
    let mut desk = Desk::with_the_repo("remove");

    desk.apply(remove("repo")).expect("remove");

    assert_eq!(desk.folders(), []);
    assert_eq!(desk.rows(), []);
}

#[test]
fn set_refused_removing_a_folder_that_is_not_there_is_refused() {
    let mut desk = Desk::with_the_repo("remove-absent");

    let refusal = desk.apply(remove("other"));

    assert_eq!(refusal, Err(String::from("there is no folder other")));
    assert_eq!(desk.rows().len(), 1);
}

#[test]
fn fold_remove_the_core_refuses_to_remove_a_folder_that_holds_a_cards_place() {
    let (_scratch, mut kit) = folder_kit("folder-settings-placed", &["true"]);
    let (card, _head) = code_card(&mut kit);

    let views = kit.intent(settings(remove("repo")));

    let refusal = failure(&views).expect("a Failed view");
    assert_eq!(refusal.error, ErrorKind::SettingsFailed);
    assert_eq!(
        refusal.text,
        format!("the folder repo holds the place of card {card} and cannot be removed")
    );
}

#[test]
fn fold_remove_a_folder_a_card_has_a_place_in_is_still_there_after_the_refusal() {
    let (_scratch, mut kit) = folder_kit("folder-settings-kept", &["true"]);
    let (_card, _head) = code_card(&mut kit);
    kit.intent(settings(remove("repo")));

    let views = kit.intent(settings(remove("repo")));

    let refusal = failure(&views).expect("a Failed view");
    assert!(refusal.text.contains("holds the place of card"));
}

#[test]
fn fold_remove_the_core_removes_a_folder_no_card_has_a_place_in() {
    let (_scratch, mut kit) = folder_kit("folder-settings-free", &["true"]);

    let views = kit.intent(settings(remove("repo")));

    assert!(answered_with_settings(&views));
}

#[test]
fn set_intent_the_core_answers_an_added_folder_with_the_settings_view() {
    let (scratch, mut kit) = folder_kit("folder-settings-core-add", &["true"]);

    let views = kit.intent(settings(add(second(&scratch))));

    assert!(answered_with_settings(&views));
}

#[test]
fn set_refused_the_core_answers_a_refused_folder_with_a_failed_view() {
    let (scratch, mut kit) = folder_kit("folder-settings-core-refused", &["true"]);
    let input = FolderInput {
        path: scratch.join("absent").display().to_string(),
        ..second(&scratch)
    };

    let views = kit.intent(settings(add(input)));

    let refusal = failure(&views).expect("a Failed view");
    assert_eq!(refusal.error, ErrorKind::SettingsFailed);
}

#[test]
fn set_view_the_settings_view_holds_an_added_folder_with_its_parts() {
    let (scratch, mut kit) = folder_kit("folder-settings-view-parts", &["true"]);

    let views = kit.intent(settings(add(second(&scratch))));

    let row = folder_rows_of(views).remove(0);
    assert_eq!(
        (row.id.as_str(), row.name.as_str(), row.branch.as_str()),
        ("second", "Another", "trunk")
    );
    assert_eq!(row.path, scratch.join("second").display().to_string());
    assert_eq!(row.gate, ["stol", "check"]);
    assert_eq!(row.place_root, None);
}

#[test]
fn set_view_the_settings_view_holds_every_folder_in_name_order() {
    let (scratch, mut kit) = folder_kit("folder-settings-view-order", &["true"]);

    let views = kit.intent(settings(add(second(&scratch))));

    let ids: Vec<String> = folder_rows_of(views)
        .into_iter()
        .map(|row| row.id)
        .collect();
    assert_eq!(ids, ["second", "repo"]);
}

#[test]
fn set_view_the_settings_view_holds_a_folders_place_root_when_it_has_one() {
    let (scratch, mut kit) = folder_kit("folder-settings-view-root", &["true"]);

    let views = kit.intent(settings(add(second(&scratch))));

    assert_eq!(
        folder_rows_of(views)[1].place_root,
        Some(scratch.join("places").display().to_string())
    );
}

#[test]
fn set_view_the_settings_view_holds_no_folder_once_it_is_removed() {
    let (_scratch, mut kit) = folder_kit("folder-settings-view-removed", &["true"]);

    let views = kit.intent(settings(remove("repo")));

    assert_eq!(folder_rows_of(views), []);
}

#[test]
fn set_view_a_folder_row_crosses_with_its_gate_and_its_place_root() {
    common::round_trip(
        &FolderRow {
            id: String::from("weaves"),
            name: String::from("Weaves"),
            path: String::from("/srv/weaves"),
            branch: String::from("main"),
            gate: vec![String::from("stol"), String::from("check")],
            scripts: vec![local("test", "stol test")],
            place_root: Some(String::from("/srv/places")),
        },
        &json!({
            "id": "weaves",
            "name": "Weaves",
            "path": "/srv/weaves",
            "branch": "main",
            "gate": ["stol", "check"],
            "scripts": [{"name": "test", "kind": "local", "words": ["stol", "test"]}],
            "placeRoot": "/srv/places",
        }),
    );
}

#[test]
fn set_view_a_folder_row_leaves_out_the_place_root_it_does_not_have() {
    common::round_trip(
        &FolderRow {
            id: String::from("notes"),
            name: String::from("Notes"),
            path: String::from("/srv/notes"),
            branch: String::from("main"),
            gate: vec![String::from("true")],
            scripts: Vec::new(),
            place_root: None,
        },
        &json!({
            "id": "notes",
            "name": "Notes",
            "path": "/srv/notes",
            "branch": "main",
            "gate": ["true"],
            "scripts": [],
        }),
    );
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

    assert_eq!(
        refusal,
        Err(String::from(
            "the gate words: a command line has 1 to 32 words"
        ))
    );
    assert_eq!(desk.folders()[0].gate, ["stol", "check"]);
}

#[test]
fn set_refused_setting_the_scripts_of_a_folder_that_is_not_there_is_refused() {
    let mut desk = Desk::empty("scripts-absent");

    let refusal = desk.apply(set_scripts(check_and_test()));

    assert_eq!(refusal, Err(String::from("there is no folder repo")));
}

/// A core over the folder `repo`, added through Settings so the core's own
/// store holds it, with the fake folder port still knowing it.
fn kit_with_the_repo_kept(test: &str) -> (Scratch, Kit) {
    let (scratch, mut kit) = folder_kit(test, &["true"]);
    kit.intent(settings(remove("repo")));
    kit.intent(settings(add(FolderInput {
        id: String::from("repo"),
        name: String::from("Repo"),
        path: scratch.join("repo").display().to_string(),
        place_root: Some(scratch.join("places").display().to_string()),
        ..second(&scratch)
    })));
    (scratch, kit)
}

#[test]
fn set_view_the_settings_view_holds_a_folders_local_scripts_and_its_gate() {
    let (_scratch, mut kit) = kit_with_the_repo_kept("folder-settings-view-scripts");

    let views = kit.intent(settings(set_scripts(check_and_test())));

    let row = folder_rows_of(views).remove(0);
    assert_eq!(row.scripts, check_and_test());
    assert_eq!(row.gate, ["stol", "test"]);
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
