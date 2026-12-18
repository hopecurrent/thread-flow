// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The hosts thread-flow ships (`src/profiles/`): each one is data, and each
//! one states what it allows.

use rstest::rstest;
use thread_flow_inference::profiles::{self, LLAMACPP, OLLAMA, OPENROUTER};
use thread_flow_inference::{Api, BadProfile, Profile};

#[test]
fn every_host_thread_flow_ships_is_a_profile_it_accepts() {
    let all = profiles::all().expect("every shipped profile reads");
    assert_eq!(all.len(), 4);
    let names: Vec<&str> = all.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(
        names,
        ["openrouter", "llamacpp", "ollama", "openrouter-decisions"]
    );
}

#[rstest]
#[case(OPENROUTER, "openrouter", true, true, Api::ChatCompletions)]
#[case(LLAMACPP, "llamacpp", true, false, Api::ChatCompletions)]
#[case(OLLAMA, "ollama", true, false, Api::ChatCompletions)]
#[case(
    thread_flow_inference::profiles::OPENROUTER_DECISIONS,
    "openrouter-decisions",
    false,
    true,
    Api::Decisions
)]
/// A host is data, and the crate's base holds only what every host has
/// (`INF-profile`).
fn a_host_states_its_wire_and_what_it_allows(
    #[case] text: &str,
    #[case] name: &str,
    #[case] schema: bool,
    #[case] preferences: bool,
    #[case] api: Api,
) {
    let profile = Profile::from_json(text).expect("a profile");
    assert_eq!(profile.name, name);
    assert_eq!(profile.api, api, "{name} and its wire");
    assert_eq!(profile.quirks.json_schema, schema, "{name} and a schema");
    assert_eq!(
        profile.quirks.preferences, preferences,
        "{name} and the serving preferences"
    );
    assert!(!profile.base_url.is_empty(), "{name} states where it is");
}

#[test]
fn the_local_hosts_state_an_address_the_person_changes() {
    let local = Profile::from_json(OLLAMA).expect("a profile");
    assert!(local.base_url.starts_with("http://127.0.0.1:"));
    assert!(
        Profile::from_json(LLAMACPP)
            .expect("a profile")
            .base_url
            .starts_with("http://127.0.0.1:")
    );
}

#[rstest]
#[case(OLLAMA, Some("30m"))]
#[case(LLAMACPP, None)]
#[case(OPENROUTER, None)]
/// Ollama keeps a model loaded for half an hour after a call, so a person's
/// next request does not wait for it to load again; the other hosts leave
/// their own default.
fn a_host_states_how_long_it_keeps_a_model_loaded(#[case] text: &str, #[case] want: Option<&str>) {
    let profile = Profile::from_json(text).expect("a profile");
    assert_eq!(profile.keep_alive.as_deref(), want);
}

/// A host is data, kept as its own JSON (`INF-profile`).
#[test]
fn a_profile_comes_back_from_its_json_the_same() {
    let profile = Profile::from_json(OPENROUTER).expect("a profile");
    let again = Profile::from_json(&profile.to_json().expect("json")).expect("a profile");
    assert_eq!(again, profile);
}

#[rstest]
#[case::the_one_named(&["FIRST_KEY"], &[("FIRST_KEY", "one")], Some("one"))]
#[case::none_set(&["FIRST_KEY"], &[], None)]
#[case::the_second(&["FIRST_KEY", "SECOND_KEY"], &[("SECOND_KEY", "two")], Some("two"))]
#[case::both(&["FIRST_KEY", "SECOND_KEY"], &[("FIRST_KEY", "one"), ("SECOND_KEY", "two")], Some("one"))]
fn a_profiles_key_comes_from_the_first_variable_it_names(
    #[case] names: &[&str],
    #[case] env: &[(&str, &str)],
    #[case] want: Option<&str>,
) {
    let mut profile = Profile::from_json(OPENROUTER).expect("a profile");
    profile.key_env = names.iter().map(|name| (*name).to_owned()).collect();
    let got = profiles::keys(&[profile], &|name| {
        env.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    });
    assert_eq!(got.get("openrouter").map(String::as_str), want);
}

#[test]
fn text_that_is_no_profile_is_refused_with_words() {
    let refused = Profile::from_json("not a profile");
    assert!(matches!(refused, Err(BadProfile::NotAProfile(_))));
}

#[test]
fn a_profile_with_no_name_is_refused() {
    let text =
        r#"{"name":" ","base_url":"http://x","api":"chat-completions","models":[],"quirks":{}}"#;
    assert_eq!(Profile::from_json(text), Err(BadProfile::NoName));
}

#[test]
fn a_profile_with_no_place_is_refused() {
    let text = r#"{"name":"x","base_url":"","api":"chat-completions","models":[],"quirks":{}}"#;
    assert_eq!(Profile::from_json(text), Err(BadProfile::NoBase));
}
