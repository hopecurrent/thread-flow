// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The doer sources: a contract every adapter passes, and each adapter's own
//! words.

mod common;

use thread_flow_domain::task::NEED_BYTES;
use thread_flow_ports::{DoerId, DoerInfo, DoerSource, Slots};
use thread_flow_service::core::Core;
use thread_flow_service::doer_sources::{
    BadModel, CHARACTER_CAPABILITIES, CODE_CAPABILITY, CharacterDoers, CharacterModel, PersonDoers,
};
use thread_flow_service::fakes::FakeDoers;
use thread_flow_service::runs::CHARACTERS_MOST;

const ROOM: Slots = Slots {
    at_work: 0,
    most: 2,
};
const FULL: Slots = Slots {
    at_work: 2,
    most: 2,
};

fn model(name: &str, code: bool, price: f64) -> CharacterModel {
    CharacterModel::new("character", name, code, price).expect("a good model")
}

fn characters() -> CharacterDoers {
    CharacterDoers::new(vec![model("small", false, 0.5), model("large", true, 15.0)])
}

/// What every doer source says, whatever it is.
fn contract(source: &dyn DoerSource) {
    [ROOM, FULL].into_iter().for_each(|slots| {
        let doers = source.doers(&slots);
        assert_eq!(doers, source.doers(&slots), "the same ask, the same answer");
        doers.iter().enumerate().for_each(|(at, doer)| {
            assert!(!doer.cost.is_nan() && doer.cost >= 0.0, "cost is a number");
            if doer.who == DoerId::Person {
                assert!(doer.cost.is_infinite(), "the person's time is not free");
            }
            doer.capabilities.iter().for_each(|need| {
                assert!(!need.is_empty() && need.len() <= NEED_BYTES);
                assert!(!need.chars().any(char::is_control));
            });
            assert!(
                doer.meets_every_need || !doer.capabilities.is_empty(),
                "a doer states what it can do, or meets every need"
            );
            assert!(
                doers.iter().skip(at + 1).all(|other| other.who != doer.who),
                "no doer twice"
            );
        });
    });
}

#[test]
fn every_adapter_passes_the_contract() {
    contract(&PersonDoers::new());
    contract(&characters());
    contract(&CharacterDoers::default());
    contract(&FakeDoers::new(vec![DoerInfo {
        who: DoerId::Person,
        capabilities: vec![String::from("a")],
        meets_every_need: false,
        free_now: true,
        cost: f64::INFINITY,
    }]));
    contract(&FakeDoers::default());
}

#[test]
fn the_person_meets_every_need_costs_their_time_and_is_free() {
    let doers = PersonDoers::new().doers(&FULL);
    assert_eq!(doers.len(), 1);
    assert_eq!(doers[0].who, DoerId::Person);
    assert!(doers[0].meets_every_need && doers[0].free_now);
    assert!(doers[0].cost.is_infinite());
}

#[test]
fn the_person_is_busy_when_the_person_says_so() {
    let mut person = PersonDoers::default();
    person.set_free(false);
    assert!(!person.doers(&ROOM)[0].free_now);
    person.set_free(true);
    assert!(person.doers(&ROOM)[0].free_now);
}

#[test]
fn an_character_for_each_model_with_the_capabilities_the_settings_give() {
    let doers = characters().doers(&ROOM);
    assert_eq!(doers.len(), 2);
    let small: Vec<&str> = doers[0].capabilities.iter().map(String::as_str).collect();
    assert_eq!(small, CHARACTER_CAPABILITIES);
    assert!(doers[1].capabilities.iter().any(|c| c == CODE_CAPABILITY));
    assert_eq!(
        doers[1].capabilities.len(),
        CHARACTER_CAPABILITIES.len() + 1
    );
    assert_eq!(
        doers[1].who,
        DoerId::Character {
            name: String::from("character"),
            model: String::from("large")
        }
    );
    assert!(!doers[0].meets_every_need);
}

#[test]
fn an_character_costs_its_models_price() {
    let doers = characters().doers(&ROOM);
    assert!((doers[0].cost - 0.5).abs() < f64::EPSILON);
    assert!((doers[1].cost - 15.0).abs() < f64::EPSILON);
}

#[test]
fn an_character_is_free_when_a_run_slot_is() {
    assert!(characters().doers(&ROOM).iter().all(|d| d.free_now));
    assert!(
        characters()
            .doers(&Slots {
                at_work: 1,
                most: 2
            })
            .iter()
            .all(|d| d.free_now)
    );
    assert!(characters().doers(&FULL).iter().all(|d| !d.free_now));
}

#[test]
fn no_model_is_no_character() {
    assert!(CharacterDoers::default().doers(&ROOM).is_empty());
}

#[test]
fn a_model_with_a_bad_price_or_no_name_is_refused() {
    [-1.0, f64::NAN, f64::INFINITY]
        .into_iter()
        .for_each(|price| {
            assert_eq!(
                CharacterModel::new("a", "m", false, price),
                Err(BadModel::Price)
            );
        });
    assert_eq!(
        CharacterModel::new("", "m", false, 1.0),
        Err(BadModel::Empty)
    );
    assert_eq!(
        CharacterModel::new("a", "", false, 1.0),
        Err(BadModel::Empty)
    );
    assert!(CharacterModel::new("a", "m", false, 0.0).is_ok());
}

#[test]
fn the_doer_id_names_the_doer_a_card_holds() {
    use thread_flow_domain::task::Doer;
    assert_eq!(DoerId::Person.task_doer(), Doer::Person);
    let id = DoerId::Character {
        name: String::from("character"),
        model: String::from("m"),
    };
    assert_eq!(
        id.task_doer(),
        Doer::Character {
            model: String::from("character")
        }
    );
    assert_eq!(DoerId::Person.label(), "person");
    assert_eq!(id.label(), "character (m)");
}

#[test]
fn the_fake_logs_the_slots_it_was_asked_with_and_can_change_its_doers() {
    let fake = FakeDoers::default();
    assert!(fake.doers(&ROOM).is_empty());
    assert!(fake.doers(&FULL).is_empty());
    assert_eq!(fake.asked(), vec![ROOM, FULL]);
    fake.set(PersonDoers::new().doers(&ROOM));
    assert_eq!(fake.doers(&ROOM).len(), 1);
}

fn core_with(doers: Vec<Box<dyn DoerSource + Send>>) -> Core {
    Core::new(common::plain_ports(doers), common::settings())
}

#[test]
fn the_core_gathers_every_sources_doers_in_order_with_its_own_slots() {
    let fake = FakeDoers::default();
    let core = core_with(vec![
        Box::new(PersonDoers::new()),
        Box::new(characters()),
        Box::new(fake.clone()),
    ]);
    let doers = core.doers();
    assert_eq!(doers.len(), 3);
    assert_eq!(doers[0].who, DoerId::Person);
    assert!(doers[1..].iter().all(|d| d.free_now));
    assert_eq!(
        fake.asked(),
        vec![Slots {
            at_work: 0,
            most: CHARACTERS_MOST
        }]
    );
}

#[test]
fn a_core_with_no_source_knows_no_doer() {
    assert!(core_with(Vec::new()).doers().is_empty());
}
