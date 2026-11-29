// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The model table: a call's name, the rule of thumb that fills the table
//! first, the ZDR choice, and the table kept as JSON.

use proptest::prelude::*;
use rstest::rstest;
use std::collections::HashSet;
use thread_flow_ports::host::Model;
use thread_flow_service::calls::{ALL, Call};
use thread_flow_service::model_table::{BadTable, FALLBACKS, ModelTable, Offered};

fn model(provider: &str, id: &str) -> Model {
    Model {
        provider: String::from(provider),
        model: String::from(id),
    }
}

fn offered(provider: &str, id: &str, input: f64, output: f64) -> Offered {
    Offered {
        model: model(provider, id),
        input,
        output,
        hosted: true,
        code: true,
    }
}

/// The service names the work each model request does with one call
/// (`CORE-calls`).
#[test]
fn every_call_has_a_name_of_its_own() {
    let names: HashSet<&str> = ALL.iter().map(|call| call.name()).collect();
    assert_eq!(names.len(), ALL.len());
}

#[rstest]
#[case(1.0, 1.0, 1.0, 0.5, "second")]
#[case(0.5, 1.0, 1.0, 1.0, "first")]
#[case(0.5, 1.0, 0.5, 1.0, "first")]
fn the_first_fill_takes_the_cheapest_output_then_the_cheapest_input(
    #[case] first_input: f64,
    #[case] first_output: f64,
    #[case] second_input: f64,
    #[case] second_output: f64,
    #[case] expected: &str,
) {
    let first = offered("first", "a", first_input, first_output);
    let second = offered("second", "b", second_input, second_output);
    let table = ModelTable::first_fill(&[first, second]);
    let row = table.for_call(Call::Title).expect("a row for a title");
    assert_eq!(row.model.provider, expected);
}

/// The model table holds no row for a run; a run's model comes from its character
/// (`CHAR-model`).
#[test]
fn the_first_fill_holds_no_row_for_a_run_and_the_cheapest_for_a_title() {
    let set = offered("set", "a", 5.0, 5.0);
    let cheap = offered("cheap", "b", 0.1, 0.1);
    let table = ModelTable::first_fill(&[set, cheap]);
    assert!(table.for_call(Call::Run).is_none());
    let title = table.for_call(Call::Title).expect("a row for a title");
    assert_eq!(title.model.provider, "cheap");
}

#[test]
fn a_call_with_no_model_to_offer_holds_no_row() {
    let table = ModelTable::first_fill(&[]);
    assert!(table.for_call(Call::Title).is_none());
    assert!(table.is_empty());
}

#[test]
fn the_first_fill_asks_a_provider_that_keeps_nothing_on_every_row() {
    let table = ModelTable::first_fill(&[offered("one", "a", 0.1, 0.1)]);
    let rows: Vec<bool> = table.rows().iter().map(|row| row.preferences.zdr).collect();
    assert!(rows.iter().all(|zdr| *zdr));
}

/// A call is answered from the model table: the model, its serving preferences,
/// and the models to fall back to in order (`CORE-calls`).
#[test]
fn the_first_fill_puts_the_rest_of_the_order_in_the_fallbacks() {
    let table =
        ModelTable::first_fill(&[offered("one", "a", 0.1, 0.1), offered("two", "b", 0.2, 0.2)]);
    let row = table.for_call(Call::Title).expect("a row for a title");
    assert_eq!(row.fallbacks, vec![model("two", "b")]);
}

#[test]
fn the_fallbacks_stop_at_their_bound() {
    let many: Vec<Offered> = (0..20)
        .map(|at| offered("many", &format!("{at}"), at as f64, at as f64))
        .collect();
    let table = ModelTable::first_fill(&many);
    let row = table.for_call(Call::Title).expect("a row for a title");
    assert_eq!(row.fallbacks.len(), FALLBACKS);
}

#[test]
fn a_call_that_comes_twice_is_refused() {
    let table = ModelTable::first_fill(&[offered("one", "a", 0.1, 0.1)]);
    let twice = vec![
        table.for_call(Call::Title).expect("a row").clone(),
        table.for_call(Call::Title).expect("a row").clone(),
    ];
    assert_eq!(
        ModelTable::new(twice),
        Err(BadTable::Repeated { call: Call::Title })
    );
}

#[test]
fn a_table_says_its_rows_and_whether_it_holds_none() {
    let filled = ModelTable::first_fill(&[offered("one", "a", 0.1, 0.1)]);
    assert!(!filled.is_empty());
    assert_eq!(filled.rows().len(), ALL.len());
    assert!(ModelTable::default().is_empty());
    assert!(ModelTable::default().rows().is_empty());
}

#[test]
fn a_table_kept_as_json_comes_back_the_same() {
    let table = ModelTable::first_fill(&[offered("one", "a", 0.1, 0.2)]);
    let again = ModelTable::from_json(&table.to_json().expect("json")).expect("a table");
    assert_eq!(again, table);
}

#[test]
fn text_that_is_not_a_table_is_refused() {
    assert!(ModelTable::from_json("not a table").is_err());
}

proptest! {
    #[test]
    fn a_filled_table_never_names_its_model_among_the_fallbacks(
        input in 0.0_f64..10.0,
        output in 0.0_f64..10.0,
    ) {
        let table = ModelTable::first_fill(&[
            offered("one", "a", input, output),
            offered("two", "b", 1.0, 1.0),
        ]);
        let row = table.for_call(Call::Title).expect("a row for a title");
        prop_assert!(!row.fallbacks.contains(&row.model));
    }
}
