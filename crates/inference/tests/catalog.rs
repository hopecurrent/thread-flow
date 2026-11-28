// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The price catalog (`src/catalog.rs`): what OpenRouter's models answer
//! states, read once and kept.

use thread_flow_inference::Catalog;

const MODELS: &str = include_str!("recordings/openrouter-models.json");

fn catalog() -> Catalog {
    Catalog::from_openrouter(MODELS, "1732500000").expect("a catalog")
}

#[test]
fn a_price_is_a_million_tokens_in_the_providers_money() {
    let catalog = catalog();
    let price = catalog
        .price("anthropic/claude-sonnet-4.6")
        .expect("a price");
    assert!((price.input - 3.0).abs() < 1e-9, "{price:?}");
    assert!((price.output - 15.0).abs() < 1e-9, "{price:?}");
    assert_eq!(
        price.cached_input.map(|cached| (cached - 0.3).abs() < 1e-9),
        Some(true)
    );
}

#[test]
fn a_model_with_no_cache_price_states_none() {
    let price = catalog().price("openai/gpt-4o-mini").expect("a price");
    assert!((price.input - 0.15).abs() < 1e-9, "{price:?}");
    assert_eq!(price.cached_input, None);
}

#[test]
fn a_free_model_costs_nothing() {
    let price = catalog().price("free/model").expect("a price");
    assert_eq!((price.input, price.output), (0.0, 0.0));
}

#[test]
fn a_model_the_catalog_does_not_price_answers_none() {
    assert_eq!(catalog().price("price-less/model"), None);
    assert_eq!(catalog().price("nowhere/at-all"), None);
}

#[test]
fn the_catalog_carries_where_it_came_from_and_when() {
    let catalog = catalog();
    assert_eq!(catalog.source, thread_flow_inference::catalog::OPENROUTER);
    assert_eq!(catalog.fetched, "1732500000");
    assert_eq!(catalog.len(), 3, "the price-less model is left out");
}

#[test]
fn a_catalog_kept_as_json_comes_back_the_same() {
    let catalog = catalog();
    let again = Catalog::from_json(&catalog.to_json().expect("json")).expect("a catalog");
    assert_eq!(again, catalog);
}

#[test]
fn text_that_is_no_catalog_is_refused() {
    assert!(Catalog::from_openrouter("not json", "0").is_err());
    assert!(Catalog::from_openrouter(r#"{"data": 1}"#, "0").is_err());
    assert!(Catalog::from_json("not json").is_err());
}
