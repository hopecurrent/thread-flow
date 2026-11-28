// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card's scripts in the core: the person sets them, a new card
//! starts with the newest card's, and a run starts one of its card's local
//! scripts in the scratch area, answered when the runner says it ended.

mod common;

use common::{Kit, kit_up, kit_with_source, settings_with};
use serde_json::json;
use std::path::{Path, PathBuf};
use thread_flow_ports::Source;
use thread_flow_ports::host::{HostError, Outcome, Question};
use thread_flow_protocol::{
    ActionKind, DoerChoice, ErrorKind, Intent, Permission, ScriptKindName, ScriptView, View,
};
use thread_flow_service::core::Event;
use thread_flow_service::fakes::{FakeSource, InPlace, Started};
use thread_flow_service::permissions::Permissions;

fn script(name: &str, kind: ScriptKindName, line: &str) -> ScriptView {
    ScriptView {
        name: name.to_owned(),
        kind,
        words: line.split(' ').map(str::to_owned).collect(),
    }
}

fn the_scripts() -> Vec<ScriptView> {
    vec![
        script("check", ScriptKindName::Local, "cargo check --offline"),
        script("lint", ScriptKindName::Local, "bash lint.sh"),
        script("all", ScriptKindName::Build, "bash check.sh"),
    ]
}

fn set(kit: &mut Kit, card: u64, scripts: Vec<ScriptView>) -> Vec<View> {
    kit.intent(Intent::SetScripts { card, scripts })
}

/// A card for the person, which starts no run.
fn persons_card(kit: &mut Kit) -> u64 {
    kit.new_card("tidy the notes", DoerChoice::Person, &[])
}

// -------------------------------------------------------- setting scripts

#[test]
fn the_person_sets_a_cards_scripts_and_the_card_shows_them() {
    let mut kit = kit_up();
    let card = persons_card(&mut kit);
    let views = set(&mut kit, card, the_scripts());
    assert!(matches!(views.as_slice(), [View::Card(view)] if view.scripts == the_scripts()));
    assert_eq!(kit.card(card).scripts, the_scripts());
}

#[test]
fn setting_scripts_again_puts_the_new_list_in_place() {
    let mut kit = kit_up();
    let card = persons_card(&mut kit);
    set(&mut kit, card, the_scripts());
    set(&mut kit, card, Vec::new());
    assert!(kit.card(card).scripts.is_empty());
}

#[test]
fn a_script_task_scripts_refuses_is_bad_text_and_keeps_nothing() {
    let mut kit = kit_up();
    let card = persons_card(&mut kit);
    let bad = vec![script("Not A Name", ScriptKindName::Local, "true")];
    let views = set(&mut kit, card, bad);
    assert!(
        matches!(views.as_slice(), [View::Failed(failed)] if failed.error == ErrorKind::BadText),
        "{views:?}"
    );
    let twice = vec![
        script("a", ScriptKindName::Local, "true"),
        script("a", ScriptKindName::Build, "true"),
    ];
    assert!(matches!(
        set(&mut kit, card, twice).as_slice(),
        [View::Failed(_)]
    ));
    assert!(kit.card(card).scripts.is_empty());
}

#[test]
fn scripts_for_a_card_that_does_not_exist_are_refused() {
    let mut kit = kit_up();
    let views = set(&mut kit, 42, the_scripts());
    assert!(
        matches!(views.as_slice(), [View::Failed(failed)] if failed.error == ErrorKind::NoSuchCard),
        "{views:?}"
    );
}

#[test]
fn a_new_card_starts_with_the_newest_cards_scripts() {
    let mut kit = kit_up();
    let first = persons_card(&mut kit);
    set(&mut kit, first, the_scripts());
    let second = persons_card(&mut kit);
    let third = persons_card(&mut kit);
    assert_eq!(kit.card(second).scripts, the_scripts());
    let newer = vec![script("fmt", ScriptKindName::Local, "cargo fmt --check")];
    set(&mut kit, third, newer.clone());
    let fourth = persons_card(&mut kit);
    assert_eq!(kit.card(fourth).scripts, newer);
}

#[test]
fn the_first_card_starts_with_no_scripts() {
    let mut kit = kit_up();
    let card = persons_card(&mut kit);
    assert!(kit.card(card).scripts.is_empty());
}

// --------------------------------------------------------- running scripts

/// A card at work in the fake source's scratch areas, with every file step
/// alone and the scripts already on it.
/// A character's card over `source`, whose run may change files alone, and
/// which starts with `scripts`: they go on a person's card first, so the
/// character's card starts with them.
fn character_card_over(source: Box<dyn Source + Send>, scripts: Vec<ScriptView>) -> (Kit, u64) {
    let permissions = Permissions::none().with(ActionKind::ChangeFile, Permission::Alone);
    let mut kit = kit_with_source(settings_with(permissions), source);
    let earlier = persons_card(&mut kit);
    set(&mut kit, earlier, scripts);
    kit.ready();
    let card = kit.new_card("check the build", DoerChoice::Character, &[]);
    (kit, card)
}

fn working_with_scripts(scripts: Vec<ScriptView>) -> (Kit, u64) {
    let (mut kit, card) = character_card_over(
        Box::new(FakeSource::new(PathBuf::from(common::FOLDER))),
        scripts,
    );
    assert_eq!(
        kit.permit(card, "run", json!({ "name": "check" })),
        Outcome::Allowed
    );
    (kit, card)
}

fn run(name: &str) -> Question {
    Question::RunScript {
        name: name.to_owned(),
    }
}

#[test]
fn a_local_script_starts_in_the_scratch_area_and_the_answer_waits() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    let (id, _) = kit.ask_and_wait(card, run("check"));
    assert_eq!(
        kit.runner.started(),
        vec![Started {
            card,
            id,
            folder: FakeSource::scratch(card),
            words: vec![
                String::from("cargo"),
                String::from("check"),
                String::from("--offline")
            ],
        }]
    );
}

#[test]
fn the_runners_end_answers_the_question() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    let (id, _) = kit.ask_and_wait(card, run("check"));
    let ended = Outcome::Ran {
        code: Some(0),
        output: String::from("Finished"),
    };
    kit.core.handle(Event::Ran {
        card,
        id,
        outcome: ended.clone(),
    });
    assert!(kit.replies().contains(&(id, ended)));
}

#[test]
fn an_end_after_the_run_settled_answers_no_one() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    let (id, _) = kit.ask_and_wait(card, run("check"));
    kit.settle_done(card, "done");
    let before = kit.replies().len();
    kit.core.handle(Event::Ran {
        card,
        id,
        outcome: Outcome::Ran {
            code: None,
            output: String::new(),
        },
    });
    assert_eq!(kit.replies().len(), before);
}

#[test]
fn a_build_script_starts_on_the_runner_and_the_answer_waits() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    let (id, _) = kit.ask_and_wait(card, run("all"));
    assert_eq!(
        kit.runner.started(),
        vec![Started {
            card,
            id,
            folder: FakeSource::scratch(card),
            words: vec![String::from("bash"), String::from("check.sh")],
        }]
    );
}

#[test]
fn a_builds_end_answers_the_question() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    let (id, _) = kit.ask_and_wait(card, run("all"));
    kit.core.handle(Event::Ran {
        card,
        id,
        outcome: Outcome::Ran {
            code: Some(1),
            output: String::from("one test failed"),
        },
    });
    assert!(kit.replies().contains(&(
        id,
        Outcome::Ran {
            code: Some(1),
            output: String::from("one test failed"),
        }
    )));
}

#[test]
fn a_passing_build_answers_with_a_clean_status() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    let (id, _) = kit.ask_and_wait(card, run("all"));
    kit.core.handle(Event::Ran {
        card,
        id,
        outcome: Outcome::Ran {
            code: Some(0),
            output: String::from("all green"),
        },
    });
    assert!(kit.replies().contains(&(
        id,
        Outcome::Ran {
            code: Some(0),
            output: String::from("all green"),
        }
    )));
}

#[test]
fn a_build_end_after_the_run_settled_answers_no_one() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    let (id, _) = kit.ask_and_wait(card, run("all"));
    kit.settle_done(card, "done");
    let before = kit.replies().len();
    kit.core.handle(Event::Ran {
        card,
        id,
        outcome: Outcome::Ran {
            code: Some(0),
            output: String::from("all green"),
        },
    });
    assert_eq!(kit.replies().len(), before);
}

#[test]
fn a_build_that_cannot_start_fails_as_the_device() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    kit.runner.refuse();
    let outcome = kit.ask(card, run("all"));
    assert!(
        matches!(
            outcome,
            Outcome::Failed {
                error: HostError::Device,
                ..
            }
        ),
        "{outcome:?}"
    );
}

#[test]
fn a_name_not_on_the_card_is_refused_with_the_names_that_are() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    let outcome = kit.ask(card, run("rm-everything"));
    assert!(
        matches!(&outcome, Outcome::Refused { reason } if reason.contains("check, lint")),
        "{outcome:?}"
    );
    assert!(kit.runner.started().is_empty());
}

#[test]
fn a_card_with_no_local_script_says_so() {
    let only_build = vec![script("all", ScriptKindName::Build, "bash check.sh")];
    let (mut kit, card) = working_with_scripts(only_build);
    assert_eq!(
        kit.ask(card, run("check")),
        Outcome::Refused {
            reason: String::from("the card's scripts are: all"),
        }
    );
}

#[test]
fn a_card_with_no_scripts_says_so() {
    let (mut kit, card) = working_with_scripts(Vec::new());
    assert_eq!(
        kit.ask(card, run("check")),
        Outcome::Refused {
            reason: String::from("the card has no script"),
        }
    );
}

#[test]
fn a_run_with_no_grant_runs_nothing() {
    let (mut kit, card) = character_card_over(
        Box::new(FakeSource::new(PathBuf::from(common::FOLDER))),
        the_scripts(),
    );
    let outcome = kit.ask(card, run("check"));
    assert!(
        matches!(
            outcome,
            Outcome::Failed {
                error: HostError::Never,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert!(kit.runner.started().is_empty());
}

#[test]
fn a_script_that_cannot_start_fails_as_the_device() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    kit.runner.refuse();
    let outcome = kit.ask(card, run("check"));
    assert!(
        matches!(
            outcome,
            Outcome::Failed {
                error: HostError::Device,
                ..
            }
        ),
        "{outcome:?}"
    );
}

/// A source in place that has no folder to run a script in.
struct NoCheckout(InPlace);

impl Source for NoCheckout {
    fn read_place(&self, card: u64, rel: &Path) -> std::io::Result<PathBuf> {
        self.0.read_place(card, rel)
    }

    fn list(&self, card: u64, rel: &Path) -> std::io::Result<Vec<String>> {
        self.0.list(card, rel)
    }

    fn files(&self, card: u64, rel: &Path) -> std::io::Result<Vec<PathBuf>> {
        self.0.files(card, rel)
    }

    fn workdir(&self, _card: u64) -> Option<PathBuf> {
        None
    }
}

#[test]
fn a_source_with_no_checkout_runs_no_script() {
    let source = NoCheckout(InPlace::new(PathBuf::from(common::FOLDER)));
    let (mut kit, card) = character_card_over(Box::new(source), the_scripts());
    kit.permit(card, "run", json!({ "name": "check" }));
    assert_eq!(
        kit.ask(card, run("check")),
        Outcome::Refused {
            reason: String::from("the card's source has no checkout to run a script in"),
        }
    );
}

#[test]
fn run_is_checked_as_a_file_step_in_the_working_folder() {
    let (mut kit, card) = working_with_scripts(the_scripts());
    assert_eq!(
        kit.permit(card, "run", json!({ "name": "lint" })),
        Outcome::Allowed
    );
}
