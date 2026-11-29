// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Characters and the cast: the role records, the character record,
//! the cast, assignment, suggestion, and the run's join of the character's
//! session, the card's log, and the role's instructions.

mod common;

use common::DATA;
use std::path::{Path, PathBuf};
use thread_flow_ports::DoerId;
use thread_flow_protocol::{ActionKind, Permission};
use thread_flow_service::characters::{
    BadCharacter, CAPABILITY_BYTES, Cast, Character, NotAdded, NotAssigned, join,
};
use thread_flow_service::doers::{Record, Strategy, Suggestion};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::roles::Role;
use thread_flow_service::sessions;

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| (*word).to_owned()).collect()
}

fn character(name: &str, caps: &[&str], cost: f64) -> Character {
    Character::new(name, &format!("{name}-model"), words(caps), cost).expect("a good character")
}

fn chosen(suggestion: &Suggestion) -> String {
    match &suggestion.chosen.as_ref().expect("a character chosen").who {
        DoerId::Person => String::from("person"),
        DoerId::Character { name, .. } => name.clone(),
    }
}

fn data() -> &'static Path {
    Path::new(DATA)
}

#[test]
fn every_role_names_its_work_its_rules_and_its_needs() {
    for role in Role::ALL {
        assert!(!role.name().is_empty());
        assert!(!role.work().is_empty());
        assert!(!role.rules().is_empty());
        assert!(!role.needs().is_empty());
    }
}

/// The service knows four roles: card maker, doer, explainer, and dealer
/// (`CAST-roles`).
#[test]
fn the_roles_are_the_four_the_owner_kept() {
    let names: Vec<&str> = Role::ALL.iter().map(|role| role.name()).collect();
    assert_eq!(names, ["card maker", "doer", "explainer", "dealer"]);
}

#[test]
fn every_role_says_its_work_its_rules_and_its_needs() {
    let works = [
        "shapes a task with the person by conversation",
        "does a task's work",
        "answers the question on a task",
        "says what matters now, the legal move, and what waits",
    ];
    for (role, work) in Role::ALL.into_iter().zip(works) {
        assert_eq!(role.work(), work);
    }
    assert_eq!(
        Role::CardMaker.rules()[0],
        "draft and ask; the person keeps or undoes the task"
    );
    assert_eq!(
        Role::Doer.rules()[0],
        "work only on the task's files, and report the result"
    );
    assert_eq!(
        Role::Explainer.rules()[0],
        "read only; explain, and change nothing"
    );
    assert_eq!(
        Role::Dealer.rules()[0],
        "read only; advise, and never move, merge, or accept"
    );
    assert_eq!(Role::CardMaker.needs(), &["draft", "ask", "ready"]);
    assert_eq!(Role::Doer.needs(), &["read", "edit", "write", "run"]);
    assert_eq!(Role::Explainer.needs(), &["read"]);
    assert_eq!(Role::Dealer.needs(), &["dispatch", "delegate"]);
}

#[test]
fn a_character_keeps_what_it_was_made_with() {
    let ada = character("ada", &["read", "draft"], 2.5);
    assert_eq!(ada.name(), "ada");
    assert_eq!(ada.model(), "ada-model");
    assert_eq!(ada.capabilities(), words(&["read", "draft"]).as_slice());
    assert!((ada.cost() - 2.5).abs() < f64::EPSILON);
    assert!(ada.free_now());
}

#[test]
fn a_character_can_be_busy() {
    let mut ada = character("ada", &["read"], 1.0);
    ada.set_free(false);
    assert!(!ada.free_now());
}

#[test]
fn a_character_fits_a_role_when_it_has_every_need() {
    let doer = character("doer", &["read", "edit", "write", "run"], 1.0);
    assert!(doer.fits(Role::Doer));
    assert!(!doer.fits(Role::CardMaker));
}

#[test]
fn a_character_fits_every_role_its_capabilities_cover() {
    let all = character(
        "all",
        &[
            "draft", "ask", "ready", "read", "edit", "write", "run", "dispatch", "delegate",
        ],
        1.0,
    );
    assert_eq!(all.roles(), Role::ALL);
    let reader = character("reader", &["read"], 1.0);
    assert_eq!(reader.roles(), vec![Role::Explainer]);
}

/// A clone's name is unique among characters (`CHAR-clone`).
#[test]
fn a_cast_rejects_a_second_character_with_the_same_name() {
    let mut cast = Cast::new();
    cast.add(character("ada", &["read"], 1.0))
        .expect("the first");
    let again = cast.add(character("ada", &["read"], 2.0));
    assert_eq!(again, Err(NotAdded::Name(String::from("ada"))));
}

#[test]
fn a_cast_of_two_characters_with_one_name_is_refused() {
    let both = vec![
        character("ada", &["read"], 1.0),
        character("ada", &["read"], 2.0),
    ];
    assert_eq!(Cast::with(both), Err(NotAdded::Name(String::from("ada"))));
}

#[test]
fn the_cast_lists_its_characters_and_those_that_fit() {
    let cast = Cast::with(vec![
        character("ada", &["read"], 1.0),
        character("bob", &["read", "edit", "write", "run"], 2.0),
    ])
    .expect("a cast");
    let names: Vec<&str> = cast.all().iter().map(Character::name).collect();
    assert_eq!(names, ["ada", "bob"]);
    let fitting: Vec<&str> = cast.fitting(Role::Doer).iter().map(|c| c.name()).collect();
    assert_eq!(fitting, ["bob"]);
    assert!(cast.get("ada").is_some());
    assert!(cast.get("ghost").is_none());
}

/// A person assigns an enabled character to a role (`CAST-assign`).
#[test]
fn assignment_takes_a_character_that_fits_the_role() {
    let cast = Cast::with(vec![character(
        "doer",
        &["read", "edit", "write", "run"],
        1.0,
    )])
    .expect("a cast");
    let got = cast.assign(7, Role::Doer, "doer").expect("assigned");
    assert_eq!(got.card, 7);
    assert_eq!(got.role, Role::Doer);
    assert_eq!(got.character, "doer");
}

#[test]
fn assignment_refuses_a_character_that_misses_a_need() {
    let cast = Cast::with(vec![character("reader", &["read"], 1.0)]).expect("a cast");
    let got = cast.assign(7, Role::Doer, "reader");
    assert_eq!(
        got,
        Err(NotAssigned::DoesNotFit {
            role: Role::Doer,
            character: String::from("reader"),
        })
    );
}

/// An assignment to a missing character is refused and changes nothing
/// (`CAST-assign`).
#[test]
fn assignment_refuses_a_character_the_cast_lacks() {
    let cast = Cast::new();
    let got = cast.assign(7, Role::Doer, "ghost");
    assert_eq!(
        got,
        Err(NotAssigned::NoSuchCharacter(String::from("ghost")))
    );
}

#[test]
fn suggestion_filters_by_the_role_and_the_card() {
    let cast = Cast::with(vec![
        character("reader", &["read"], 1.0),
        character("doer", &["read", "edit", "write", "run"], 2.0),
    ])
    .expect("a cast");
    let suggestion = cast.suggest(Role::Doer, &[], &Record::new(), Strategy::Best);
    assert_eq!(chosen(&suggestion), "doer");
    assert_eq!(suggestion.filtered.len(), 1);
    assert_eq!(suggestion.filtered[0].missed, "edit");
}

#[test]
fn suggestion_binds_the_cheapest_that_can() {
    let cast = Cast::with(vec![
        character("pricey", &["read", "edit", "write", "run"], 15.0),
        character("cheap", &["read", "edit", "write", "run"], 0.5),
    ])
    .expect("a cast");
    let suggestion = cast.suggest(Role::Doer, &[], &Record::new(), Strategy::Best);
    assert_eq!(chosen(&suggestion), "cheap");
    assert!(suggestion.reason.contains("cheapest"));
}

#[test]
fn suggestion_counts_the_card_needs_with_the_role_needs() {
    let cast = Cast::with(vec![
        character("plain", &["read", "edit", "write", "run"], 1.0),
        character(
            "runner",
            &["read", "edit", "write", "run", "make a phone call"],
            2.0,
        ),
    ])
    .expect("a cast");
    let suggestion = cast.suggest(
        Role::Doer,
        &words(&["make a phone call"]),
        &Record::new(),
        Strategy::Best,
    );
    assert_eq!(chosen(&suggestion), "runner");
}

#[test]
fn join_gives_the_character_session_the_card_log_and_the_role_instructions() {
    let ada = character("ada", &["read", "edit", "write", "run"], 1.0);
    let got = join(data(), &ada, 7, Role::Doer);
    assert_eq!(
        got.session.memory(),
        sessions::character_file(data(), "ada")
    );
    assert_eq!(got.log, sessions::file(data(), 7));
    assert_eq!(got.instructions[0], Role::Doer.work());
    assert!(
        got.instructions
            .contains(&String::from(Role::Doer.rules()[0]))
    );
}

#[test]
fn the_character_owns_its_session() {
    let ada = character("ada", &["read"], 1.0);
    assert_eq!(
        ada.session(data()).memory(),
        PathBuf::from("/data/sessions/character-ada.jsonl")
    );
}

#[test]
fn a_session_holds_a_tool_instance_and_its_state() {
    let ada = character("ada", &["read"], 1.0);
    let mut session = ada.session(data());
    assert!(session.tools().is_empty());
    assert_eq!(session.tool("browser"), None);
    session.set_tool("browser", "example.com open");
    assert_eq!(session.tool("browser"), Some("example.com open"));
    session.set_tool("browser", "example.org open");
    assert_eq!(session.tool("browser"), Some("example.org open"));
    assert_eq!(session.tools().len(), 1);
    assert_eq!(session.tools()[0].tool(), "browser");
    assert_eq!(session.tools()[0].state(), "example.org open");
}

#[test]
fn a_session_holds_the_permissions_in_force() {
    let ada = character("ada", &["read"], 1.0);
    let mut session = ada.session(data());
    assert_eq!(session.permissions(), &Permissions::none());
    let allowed = Permissions::none().with(ActionKind::CallAi, Permission::Alone);
    session.set_permissions(allowed.clone());
    assert_eq!(session.permissions(), &allowed);
}

/// A clone is editable and carries its own session, apart from its template
/// (`CHAR-clone`).
#[test]
fn a_clone_has_its_own_tool_state() {
    let ada = character("ada", &["read"], 1.0);
    let mut one = ada.session(data());
    let mut two = ada.session(data());
    one.set_tool("browser", "example.com open");
    assert_eq!(two.tool("browser"), None);
    two.set_tool("browser", "example.org open");
    assert_ne!(one.tool("browser"), two.tool("browser"));
}

#[test]
fn the_character_session_file_is_named_for_the_character() {
    assert_eq!(
        sessions::character_file(data(), "ada"),
        PathBuf::from("/data/sessions/character-ada.jsonl")
    );
}

#[test]
fn the_same_character_keeps_one_session_across_cards() {
    let ada = character("ada", &["read"], 1.0);
    let one = join(data(), &ada, 1, Role::Explainer);
    let two = join(data(), &ada, 2, Role::Explainer);
    assert_eq!(one.session.memory(), two.session.memory());
    assert_ne!(one.log, two.log);
}

#[test]
fn a_character_name_that_cannot_be_a_file_name_is_refused() {
    for bad in ["", "  ", "a/b", "a\\b", ".", ".."] {
        let got = Character::new(bad, "model", Vec::new(), 0.0);
        assert_eq!(got, Err(BadCharacter::Name(bad.to_owned())), "{bad:?}");
    }
}

#[test]
fn a_character_with_no_model_is_refused() {
    let got = Character::new("ada", "  ", Vec::new(), 0.0);
    assert_eq!(got, Err(BadCharacter::Model));
}

#[test]
fn a_character_with_a_bad_cost_is_refused() {
    let got = Character::new("ada", "model", Vec::new(), -1.0);
    assert_eq!(got, Err(BadCharacter::Cost(-1.0)));
}

#[test]
fn a_character_with_a_bad_capability_is_refused() {
    let long = "x".repeat(CAPABILITY_BYTES + 1);
    let got = Character::new("ada", "model", vec![long.clone()], 0.0);
    assert_eq!(got, Err(BadCharacter::Capability(long)));
}
