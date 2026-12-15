// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The prompt and the model's reply (`WALK-prompt`, `WALK-reply`).

use rstest::rstest;
use serde_json::json;
use thread_flow_walk::form::{Fact, Form};
use thread_flow_walk::read::{PROMPT, Reply, asking, reply};
use thread_flow_walk::settings::Settings;

/// `WALK-tests-prompt`, `WALK-prompt`.
#[test]
fn walk_prompt_the_kept_prompt_is_under_a_thousand_bytes() {
    assert!(PROMPT.len() < 1000, "{} bytes", PROMPT.len());
}

#[test]
fn walk_prompt_the_kept_prompt_asks_for_the_one_json_object() {
    assert!(PROMPT.contains(r#"{"value": <the fact>}"#));
    assert!(PROMPT.contains(r#"{"value": null, "say": "#));
}

#[test]
fn walk_prompt_the_model_is_handed_the_fact_its_question_its_form_and_the_answer() {
    let fact = Fact {
        name: String::from("port"),
        question: String::from("Which port?"),
        form: Form::Port,
    };
    assert_eq!(
        asking(&fact, "eighty eighty"),
        "Fact: port\nQuestion asked: Which port?\nForm: a port: a whole number from 1 to 65535\nThe person's answer:\neighty eighty"
    );
}

#[rstest]
#[case::a_value(r#"{"value": "Tiny"}"#, Reply::Value(json!("Tiny")))]
#[case::a_value_with_space_around(" \n{\"value\": 8080}\n", Reply::Value(json!(8080)))]
#[case::no_value_and_a_sentence(
    r#"{"value": null, "say": " Give the full path. "}"#,
    Reply::Missing(Some(String::from("Give the full path.")))
)]
#[case::a_sentence_at_its_most(
    &format!(r#"{{"value": null, "say": "{}"}}"#, "s".repeat(200)),
    Reply::Missing(Some("s".repeat(200)))
)]
#[case::no_value_and_no_sentence(r#"{"value": null}"#, Reply::Missing(None))]
#[case::an_empty_sentence(r#"{"value": null, "say": "  "}"#, Reply::Missing(None))]
#[case::a_sentence_that_is_no_text(r#"{"value": null, "say": 3}"#, Reply::Missing(None))]
#[case::a_sentence_too_long(
    &format!(r#"{{"value": null, "say": "{}"}}"#, "s".repeat(201)),
    Reply::Missing(None)
)]
#[case::a_sentence_of_two_lines(r#"{"value": null, "say": "one\ntwo"}"#, Reply::Missing(None))]
#[case::words("Done.", Reply::Unreadable)]
#[case::nothing("", Reply::Unreadable)]
#[case::a_code_fence("```json\n{\"value\": \"Tiny\"}\n```", Reply::Unreadable)]
#[case::words_after_the_object(r#"{"value": "Tiny"} is the name"#, Reply::Unreadable)]
#[case::a_list(r#"[{"value": "Tiny"}]"#, Reply::Unreadable)]
#[case::text(r#""Tiny""#, Reply::Unreadable)]
#[case::no_value_key(r#"{"say": "Give the full path."}"#, Reply::Unreadable)]
#[case::another_key(r#"{"value": "Tiny", "next": "port"}"#, Reply::Unreadable)]
fn walk_reply_a_reply_is_the_one_json_object_or_unreadable(
    #[case] text: &str,
    #[case] read: Reply,
) {
    assert_eq!(reply(text), read);
}

#[test]
fn walk_model_the_kept_settings_name_the_model_its_price_and_the_caps() {
    let settings = Settings::kept().expect("the kept settings read");
    assert_eq!(
        (
            settings.profile.as_str(),
            settings.model.as_str(),
            settings.price.input,
            settings.price.output,
            settings.base_env.as_str(),
            settings.output_tokens,
            settings.answer_bytes,
            settings.prompt_bytes,
            settings.tries,
            settings.seconds,
        ),
        (
            "openrouter",
            "deepseek/deepseek-v4-flash",
            0.072,
            0.144,
            "THREAD_FLOW_WALK_BASE",
            100,
            500,
            2000,
            3,
            30,
        )
    );
}

#[test]
fn walk_model_settings_with_a_key_they_do_not_know_are_refused() {
    let refused = Settings::from_json(r#"{"model": "a/b"}"#).expect_err("refused");
    assert!(refused.starts_with("the settings: "), "{refused}");
}
