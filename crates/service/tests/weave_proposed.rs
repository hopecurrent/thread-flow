// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A character proposes a weave (`specs/11-weaves.md`, section 2.10): the
//! core holds the proposal for the person, adds nothing without the person's
//! yes to that very call, adds the weave on that yes, and remembers a no for
//! the rest of the run.

mod common;

use common::{Kit, kit_with, settings};
use rstest::rstest;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_ports::host::{HostError, Outcome, Question, SaidIn, WeaveNeed};
use thread_flow_protocol::{
    ActionKind, Decision, DoerChoice, Intent, Permission, SettingsOp, WeaveInput,
    WeaveRuns as ProtocolRuns,
};
use thread_flow_service::core::Settings;
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{Registry, WeaveRuns};

/// A card at work under `permission` for changing a definition, with the
/// registry the core shares with the test.
fn working(permission: Permission) -> (Kit, u64, Arc<Mutex<Registry>>) {
    let registry = Arc::new(Mutex::new(Registry::default()));
    let mut kit = kit_with(Settings {
        permissions: Permissions::for_a_new_character()
            .with(ActionKind::ChangeDefinition, permission),
        registry: Arc::clone(&registry),
        ..settings()
    });
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    (kit, card, registry)
}

fn args(name: &str, file: &str) -> Value {
    json!({
        "name": name,
        "file": file,
        "port": 8123,
        "needs": [{ "what": "git", "said_in": "weave" }]
    })
}

fn call(name: &str, file: &str) -> Question {
    Question::AddWeave {
        name: name.to_owned(),
        file: format!("/work/{file}"),
        port: Some(8123),
        needs: vec![WeaveNeed {
            what: String::from("git"),
            said_in: SaidIn::Weave,
        }],
    }
}

fn no_weaves(registry: &Arc<Mutex<Registry>>) -> bool {
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .weaves()
        .is_empty()
}

fn without_a_yes() -> Outcome {
    Outcome::Failed {
        error: HostError::Never,
        text: String::from("no weave is added without the person's yes"),
    }
}

/// The proposal waits for the person on the card, with what the weave may reach
/// (`WEAVE-propose-held`).
#[test]
fn a_proposed_weave_waits_for_the_person_on_the_card() {
    let (mut kit, card, registry) = working(Permission::Propose);
    let _ = kit.propose(card, "add-weave", args("Loop", "loop.stol.json"));
    let view = kit.card(card);
    assert_eq!(view.proposals.len(), 1);
    assert_eq!(view.proposals[0].tool, "add-weave");
    assert_eq!(view.proposals[0].action, ActionKind::ChangeDefinition);
    assert!(
        view.proposals[0]
            .summary
            .ends_with("it may reach: git (only the character says)")
    );
    assert!(no_weaves(&registry));
}

/// Whatever the permissions say, the call waits for the person, and the core adds no
/// weave before a yes (`WEAVE-propose-yes`).
#[rstest]
#[case(Permission::Propose)]
#[case(Permission::Alone)]
fn no_weave_is_added_without_the_persons_yes(#[case] permission: Permission) {
    let (mut kit, card, registry) = working(permission);
    assert_eq!(
        kit.ask(card, call("Loop", "loop.stol.json")),
        without_a_yes()
    );
    let (_ask, _) = kit.propose(card, "add-weave", args("Loop", "loop.stol.json"));
    assert_eq!(
        kit.ask(card, call("Loop", "loop.stol.json")),
        without_a_yes(),
        "a proposal still waiting is no yes"
    );
    assert!(no_weaves(&registry));
}

/// A character that may never change a definition is refused at once
/// (`WEAVE-propose-permit`).
#[test]
fn a_character_that_may_never_change_a_definition_is_refused() {
    let (mut kit, card, registry) = working(Permission::Never);
    assert_eq!(
        kit.permit(card, "add-weave", args("Loop", "loop.stol.json")),
        Outcome::Refused {
            reason: String::from("the permissions never allow this")
        }
    );
    assert!(kit.card(card).proposals.is_empty());
    assert!(no_weaves(&registry));
}

/// The yes covers the call the person saw and nothing else (`WEAVE-propose-held`).
#[rstest]
#[case(call("Other", "loop.stol.json"))]
#[case(call("Loop", "other.stol.json"))]
#[case(Question::AddWeave {
    name: String::from("Loop"),
    file: String::from("/work/loop.stol.json"),
    port: None,
    needs: Vec::new(),
})]
fn a_yes_covers_only_the_weave_the_person_saw(#[case] other: Question) {
    let (mut kit, card, registry) = working(Permission::Propose);
    let (ask, _) = kit.propose(card, "add-weave", args("Loop", "loop.stol.json"));
    let _ = kit.decide(card, ask, Decision::Allow);
    assert_eq!(kit.ask(card, other), without_a_yes());
    assert!(no_weaves(&registry));
}

/// A yes is used once: the same call a second time waits for another yes
/// (`WEAVE-propose-held`).
#[test]
fn a_yes_is_good_for_one_call() {
    let (mut kit, card, _registry) = working(Permission::Propose);
    let (ask, _) = kit.propose(card, "add-weave", args("Loop", "loop.stol.json"));
    let _ = kit.decide(card, ask, Decision::Allow);
    assert_ne!(
        kit.ask(card, call("Loop", "loop.stol.json")),
        without_a_yes()
    );
    assert_eq!(
        kit.ask(card, call("Loop", "loop.stol.json")),
        without_a_yes()
    );
}

/// A no is remembered for the run: the character is told, and the same weave, by its
/// name or by its file, is not proposed again (`WEAVE-propose-held`).
#[rstest]
#[case(args("Loop", "loop.stol.json"))]
#[case(args("Loop", "elsewhere.stol.json"))]
#[case(args("Renamed", "loop.stol.json"))]
fn a_declined_weave_is_not_proposed_again_in_the_run(#[case] again: Value) {
    let (mut kit, card, registry) = working(Permission::Propose);
    let (ask, _) = kit.propose(card, "add-weave", args("Loop", "loop.stol.json"));
    let _ = kit.decide(card, ask, Decision::Refuse);
    assert!(
        kit.replies().iter().any(|(id, outcome)| *id == ask
            && *outcome
                == Outcome::Refused {
                    reason: String::from("the person refused this")
                }),
        "the character is told"
    );
    assert_eq!(
        kit.permit(card, "add-weave", again),
        Outcome::Refused {
            reason: String::from(
                "the person said no to adding this weave in this run: do not propose it again"
            )
        }
    );
    assert!(kit.card(card).proposals.is_empty());
    assert!(no_weaves(&registry));
}

/// Another weave may still be proposed after a no (`WEAVE-propose-held`).
#[test]
fn another_weave_may_be_proposed_after_a_no() {
    let (mut kit, card, _registry) = working(Permission::Propose);
    let (ask, _) = kit.propose(card, "add-weave", args("Loop", "loop.stol.json"));
    let _ = kit.decide(card, ask, Decision::Refuse);
    let _ = kit.propose(card, "add-weave", args("Other", "other.stol.json"));
    assert_eq!(kit.card(card).proposals.len(), 1);
}

/// `rest` under the root of this device's disk, where a path written from
/// `/` is absolute on Unix and is not on Windows (`WEAVE-validate`).
fn on_this_device(rest: &str) -> PathBuf {
    let here = std::env::current_dir().expect("a current folder");
    here.ancestors().last().expect("a root").join(rest)
}

/// A weave of two made-up states, as written.
const WRITTEN: &[u8] =
    br#"{"weavecode":0.1,"start":"plover","state":{"plover":{"move":[{"completed":"dunlin"}]},"dunlin":{"rests":"finished"}}}"#;

/// A card at work in a folder absolute on this device that holds the weave
/// files `loop.stol.json` and `first.stol.json`, where a character may
/// propose a change of a definition.
fn placed() -> (Kit, u64, Arc<Mutex<Registry>>, PathBuf) {
    let registry = Arc::new(Mutex::new(Registry::default()));
    let folder = on_this_device("work");
    let mut kit = kit_with(Settings {
        permissions: Permissions::for_a_new_character()
            .with(ActionKind::ChangeDefinition, Permission::Propose),
        registry: Arc::clone(&registry),
        folder: folder.clone(),
        ..settings()
    });
    for file in ["loop.stol.json", "first.stol.json"] {
        kit.files
            .put(&folder.join(file).display().to_string(), WRITTEN);
    }
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    (kit, card, registry, folder)
}

fn placed_call(name: &str, port: Option<u16>) -> Question {
    Question::AddWeave {
        name: name.to_owned(),
        file: String::from("loop.stol.json"),
        port,
        needs: Vec::new(),
    }
}

fn placed_args(name: &str, port: Option<u16>) -> Value {
    let mut args = json!({ "name": name, "file": "loop.stol.json", "needs": [] });
    if let Some(port) = port {
        args["port"] = json!(port);
    }
    args
}

/// The person's yes, then the call it covers.
fn approved(kit: &mut Kit, card: u64, name: &str, port: Option<u16>) -> Outcome {
    let (ask, _) = kit.propose(card, "add-weave", placed_args(name, port));
    let _ = kit.decide(card, ask, Decision::Allow);
    kit.ask(card, placed_call(name, port))
}

fn runs_of(registry: &Arc<Mutex<Registry>>, id: &str) -> Option<WeaveRuns> {
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .weave(id)
        .and_then(|weave| weave.runs.clone())
}

/// On the person's yes the weave is added as one Thread Flow runs, under the
/// id its name makes, from its file's absolute place, at the port the call
/// named, and the run hears its id and address (`WEAVE-propose-apply`).
#[test]
fn a_yes_adds_the_weave_and_the_run_hears_its_id_and_address() {
    let (mut kit, card, registry, folder) = placed();
    assert_eq!(
        approved(&mut kit, card, "The Loop", Some(8123)),
        Outcome::Lines {
            lines: vec![String::from(
                "the weave the-loop is added and answers at http://127.0.0.1:8123"
            )],
            more: false,
        }
    );
    let runs = runs_of(&registry, "the-loop").expect("the weave is added");
    assert_eq!(
        runs.file,
        folder.join("loop.stol.json").display().to_string()
    );
    assert_eq!(runs.port, 8123);
}

/// The call carries what the weave needs as plain text and no setting, so
/// the weave a yes adds has none (`WEAVE-propose-apply`).
#[test]
fn a_weave_a_yes_adds_has_no_settings() {
    let (mut kit, card, registry, _folder) = placed();
    let _ = approved(&mut kit, card, "The Loop", Some(8123));

    let settings = registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .weave("the-loop")
        .map(|weave| weave.settings.len());
    assert_eq!(settings, Some(0));
}

/// A call with no port gets the port the server found free at that moment
/// (`WEAVE-propose-apply`).
#[test]
fn a_yes_with_no_port_adds_the_weave_at_a_free_port() {
    let (mut kit, card, registry, _folder) = placed();
    kit.core.set_free_port(Box::new(|| Ok(7911)));
    let Outcome::Lines { lines, .. } = approved(&mut kit, card, "Loop", None) else {
        panic!("the weave is added");
    };
    let runs = runs_of(&registry, "loop").expect("the weave is added");
    assert_eq!(runs.port, 7911);
    assert_eq!(
        lines,
        vec![format!(
            "the weave loop is added and answers at http://127.0.0.1:{}",
            runs.port
        )]
    );
}

/// When no free port is found, the run hears why, and nothing is added
/// (`WEAVE-propose-apply`).
#[test]
fn a_yes_with_no_port_and_no_free_port_adds_nothing() {
    let (mut kit, card, registry, _folder) = placed();
    kit.core
        .set_free_port(Box::new(|| Err(String::from("every port is taken"))));
    let outcome = approved(&mut kit, card, "Loop", None);
    let Outcome::Failed { error, text } = outcome else {
        panic!("the weave is not added: {outcome:?}");
    };
    assert_eq!(error, HostError::Device);
    assert!(text.contains("every port is taken"), "{text}");
    assert_eq!(runs_of(&registry, "loop"), None);
}

/// The registry's refusal reaches the run in the registry's words, and
/// nothing is added (`WEAVE-propose-apply`).
#[test]
fn the_registrys_refusal_reaches_the_run_and_nothing_is_added() {
    let (mut kit, card, registry, folder) = placed();
    let _ = kit.intent(Intent::Settings {
        op: SettingsOp::AddWeave {
            weave: WeaveInput {
                id: String::from("first"),
                name: String::from("Loop"),
                address: String::new(),
                token_env: None,
                runs: Some(ProtocolRuns {
                    file: folder.join("first.stol.json").display().to_string(),
                    port: 9001,
                }),
                settings: Vec::new(),
            },
        },
    });
    assert_eq!(
        approved(&mut kit, card, "Loop", Some(8123)),
        Outcome::Failed {
            error: HostError::Device,
            text: String::from("the weave name \"Loop\" is already taken"),
        }
    );
    assert!(runs_of(&registry, "loop").is_none());
    assert_eq!(
        registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .weaves()
            .len(),
        1
    );
}

/// An approved add asks the program around the core to look again for the
/// weaves to start, as the person's own add does (`WEAVE-propose-apply`).
#[test]
fn an_approved_add_asks_for_a_look_at_the_weaves() {
    let (mut kit, card, _registry, _folder) = placed();
    let _ = kit.core.take_weaves_look();
    let (ask, _) = kit.propose(card, "add-weave", placed_args("Loop", Some(8123)));
    let _ = kit.decide(card, ask, Decision::Allow);
    assert!(!kit.core.take_weaves_look(), "a yes alone adds nothing");
    let _ = kit.ask(card, placed_call("Loop", Some(8123)));
    assert!(kit.core.take_weaves_look());
}
