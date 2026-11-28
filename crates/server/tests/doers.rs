// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The doer sources the program composes.

use thread_flow_ports::host::Model;
use thread_flow_ports::{DoerId, Slots};
use thread_flow_server::doers::{model_name, sources};
use thread_flow_service::calls::Call;
use thread_flow_service::model_table::{Entry, Offered, Preferences};

const ROOM: Slots = Slots {
    at_work: 0,
    most: 2,
};

fn provider() -> Model {
    Model {
        provider: String::from("anthropic"),
        model: String::from("small"),
    }
}

fn offering(code: bool, price: f64) -> Offered {
    Offered {
        model: provider(),
        input: price,
        output: price,
        hosted: true,
        code,
    }
}

fn all(offered: &[Offered]) -> Vec<thread_flow_ports::DoerInfo> {
    sources(None, offered, "character")
        .expect("sources")
        .iter()
        .flat_map(|s| s.doers(&ROOM))
        .collect()
}

#[test]
fn with_no_model_there_is_only_the_person() {
    let doers = all(&[]);
    assert_eq!(doers.len(), 1);
    assert_eq!(doers[0].who, DoerId::Person);
}

#[test]
fn a_model_gives_a_character_with_its_price_from_the_settings() {
    let doers = all(&[offering(false, 4.5)]);
    assert_eq!(doers.len(), 2);
    assert_eq!(
        doers[1].who,
        DoerId::Character {
            name: String::from("character"),
            model: String::from("anthropic/small")
        }
    );
    assert!((doers[1].cost - 4.5).abs() < f64::EPSILON);
    assert!(!doers[1].capabilities.iter().any(|c| c == "write code"));
}

#[test]
fn a_model_marked_for_code_can_write_code() {
    let doers = all(&[offering(true, 0.0)]);
    assert!(doers[1].capabilities.iter().any(|c| c == "write code"));
}

#[test]
fn an_empty_character_name_is_a_line_for_the_person() {
    assert!(sources(None, &[offering(true, 0.0)], "").is_err());
}

#[test]
fn the_model_is_named_as_the_command_line_names_it() {
    assert_eq!(model_name(&provider()), "anthropic/small");
}

/// A run's row for `model`, priced at `input` and `output`.
fn run_row(model: Model, input: f64, output: f64) -> Entry {
    Entry {
        call: Call::Run,
        model,
        preferences: Preferences::default(),
        fallbacks: Vec::new(),
        input,
        output,
        hosted: true,
        price_source: None,
        price_fetched: None,
    }
}

#[test]
fn a_run_row_says_the_model_and_the_settings_say_whether_it_may_write_code() {
    let row = run_row(
        Model {
            provider: String::from("anthropic"),
            model: String::from("small"),
        },
        1.0,
        2.0,
    );
    let got = sources(Some(&row), &[offering(true, 9.0)], "character")
        .expect("sources")
        .iter()
        .flat_map(|s| s.doers(&ROOM))
        .collect::<Vec<_>>();
    assert!((got[1].cost - 2.0).abs() < f64::EPSILON);
    assert!(got[1].capabilities.iter().any(|c| c == "write code"));
}

#[test]
fn a_run_model_the_settings_do_not_offer_holds_no_approval_for_code() {
    let row = run_row(
        Model {
            provider: String::from("other"),
            model: String::from("large"),
        },
        1.0,
        1.0,
    );
    let got = sources(Some(&row), &[offering(true, 9.0)], "character")
        .expect("sources")
        .iter()
        .flat_map(|s| s.doers(&ROOM))
        .collect::<Vec<_>>();
    assert_eq!(
        got[1].who,
        DoerId::Character {
            name: String::from("character"),
            model: String::from("other/large")
        }
    );
    assert!(!got[1].capabilities.iter().any(|c| c == "write code"));
}
