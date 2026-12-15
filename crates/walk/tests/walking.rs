// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! One run of the command over a recording of the model's wire
//! (`WALK-order`): no test here reaches a model or holds a key.

use rstest::rstest;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use thread_flow_inference::{Adapters, Recorded, Request, profiles};
use thread_flow_walk::read::PROMPT;
use thread_flow_walk::settings::Settings;
use thread_flow_walk::walk::Walk;

/// A device whose only files are under `/here/`.
fn is_file(path: &str) -> bool {
    path.starts_with("/here/")
}

/// The example job's facts: a file, then a name.
fn wanted() -> Value {
    json!([
        {"name": "file", "question": "Which file holds the weave? Give its full path.", "form": "file", "suffix": ".stol.json"},
        {"name": "name", "question": "What do you want to call it?", "form": "text"},
    ])
}

/// A record that was asked for the file and answered with `answer`.
fn answered(answer: &str) -> Value {
    json!({"wanted": wanted(), "asked": "file", "answered": true, "answer": answer})
}

/// The model host's answer that says `content`, with 230 tokens in and 14
/// out, and `cost` when the host states one.
fn host_says(content: &str, cost: Option<f64>) -> String {
    json!({
        "choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": content}}],
        "usage": {"prompt_tokens": 230, "completion_tokens": 14, "cost": cost},
    })
    .to_string()
}

/// What one run gave, and what went to the model's wire.
struct Ran {
    record: Result<Value, String>,
    sent: Vec<Request>,
}

impl Ran {
    /// One field of the record printed.
    fn field(&self, name: &str) -> Value {
        self.record
            .as_ref()
            .expect("a record")
            .get(name)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// The body of the one request sent.
    fn body(&self) -> Value {
        serde_json::from_str(&self.sent.first().expect("a request").body).expect("JSON")
    }
}

/// Runs once over `record`, the host answering `status` and `body`, with a
/// key or with none, and with `job` when the command was given one.
fn run_with(record: Value, status: u16, body: &str, key: bool, job: Option<&Value>) -> Ran {
    let settings = Settings::kept().expect("the kept settings");
    let wire = Arc::new(Recorded::answering(status, body));
    let profile = profiles::all()
        .expect("the profiles")
        .into_iter()
        .find(|profile| profile.name == settings.profile)
        .expect("the profile");
    let keys = BTreeMap::from([(profile.name.clone(), String::from("sk-test"))]);
    let adapters = Adapters::new(wire.clone(), vec![profile], keys);
    let walk = Walk {
        settings: &settings,
        providers: &adapters,
        no_key: (!key).then_some("OPENROUTER_API_KEY"),
        is_file: &is_file,
        job,
    };
    let record = futures::executor::block_on(walk.run(record));
    Ran {
        record,
        sent: wire.sent(),
    }
}

/// Runs once over `record`, the model saying `content`.
fn run(record: Value, content: &str) -> Ran {
    run_with(record, 200, &host_says(content, None), true, None)
}

const NO_COST: &str = r#"{"model":"deepseek/deepseek-v4-flash","calls":0,"tokens_in":0,"tokens_out":0,"dollars":0.0}"#;

/// `WALK-order`, `WALK-record`: a field the command does not know is kept.
#[test]
fn walk_order_the_first_run_asks_the_first_question_and_calls_no_model() {
    let ran = run(json!({"wanted": wanted(), "statement": "add my weave"}), "");
    assert_eq!(
        ran.record,
        Ok(json!({
            "wanted": wanted(),
            "statement": "add my weave",
            "answered": false,
            "complete": false,
            "asked": "file",
            "question": "Which file holds the weave? Give its full path.",
            "have": {},
            "cost": serde_json::from_str::<Value>(NO_COST).expect("JSON"),
        }))
    );
    assert_eq!(ran.sent.len(), 0);
}

#[test]
fn walk_order_the_questions_come_in_the_order_the_job_lists_its_facts() {
    let ran = run(
        json!({"wanted": wanted(), "have": {"file": "/here/tiny.stol.json"}}),
        "",
    );
    assert_eq!(
        (ran.field("asked"), ran.field("question")),
        (json!("name"), json!("What do you want to call it?"))
    );
}

#[test]
fn walk_fixed_first_an_answer_that_has_the_form_is_taken_with_no_model_call() {
    let ran = run(answered("  /here/tiny.stol.json\n"), "");
    assert_eq!(ran.field("have"), json!({"file": "/here/tiny.stol.json"}));
    assert_eq!(ran.field("asked"), json!("name"));
    assert_eq!(ran.field("said"), Value::Null);
    assert_eq!(ran.sent.len(), 0);
}

#[test]
fn walk_order_the_answer_is_cleared_and_the_record_is_complete_with_the_last_fact() {
    let ran = run(
        json!({
            "wanted": wanted(), "have": {"file": "/here/tiny.stol.json"}, "asked": "name",
            "question": "What do you want to call it?", "said": "Give one line.",
            "answered": true, "answer": "Tiny",
        }),
        "",
    );
    assert_eq!(
        ran.record,
        Ok(json!({
            "wanted": wanted(),
            "have": {"file": "/here/tiny.stol.json", "name": "Tiny"},
            "answered": false,
            "complete": true,
            "cost": serde_json::from_str::<Value>(NO_COST).expect("JSON"),
        }))
    );
}

#[test]
fn walk_model_an_answer_among_other_words_is_read_by_one_call() {
    let ran = run(
        answered("it is /here/tiny.stol.json, I think"),
        r#"{"value": "/here/tiny.stol.json"}"#,
    );
    assert_eq!(ran.field("have"), json!({"file": "/here/tiny.stol.json"}));
    assert_eq!(ran.field("asked"), json!("name"));
    assert_eq!(ran.sent.len(), 1);
}

#[test]
fn walk_prompt_the_call_holds_the_kept_prompt_the_one_fact_and_the_caps() {
    let ran = run(
        answered("it is /here/tiny.stol.json, I think"),
        r#"{"value": "/here/tiny.stol.json"}"#,
    );
    assert_eq!(
        ran.body(),
        json!({
            "model": "deepseek/deepseek-v4-flash",
            "stream": false,
            "temperature": 0.0,
            "max_tokens": 100,
            "messages": [
                {"role": "system", "content": PROMPT},
                {"role": "user", "content": "Fact: file\nQuestion asked: Which file holds the weave? Give its full path.\nForm: the full path of a file on this device, starting with / and ending in .stol.json\nThe person's answer:\nit is /here/tiny.stol.json, I think"},
            ],
        })
    );
}

#[test]
fn walk_prompt_the_model_is_not_told_another_facts_value() {
    let ran = run(
        json!({
            "wanted": wanted(), "have": {"file": "/here/kept-apart.stol.json"}, "asked": "name",
            "answered": true, "answer": "call it\nTiny",
        }),
        r#"{"value": "Tiny"}"#,
    );
    assert_eq!(ran.field("have").get("name"), Some(&json!("Tiny")));
    assert!(
        !ran.sent
            .first()
            .expect("a request")
            .body
            .contains("kept-apart")
    );
}

const NEEDS: &str =
    "Give the full path of a file on this device, starting with / and ending in .stol.json.";

/// `WALK-checked`, `WALK-reply`, `WALK-said`.
#[rstest]
#[case::words("Done.", &format!("That answer could not be read. {NEEDS}"))]
#[case::another_key(r#"{"value": "/here/tiny.stol.json", "next": "name"}"#, &format!("That answer could not be read. {NEEDS}"))]
#[case::a_value_that_is_no_file(r#"{"value": "/nowhere/tiny.stol.json"}"#, &format!("No file is at that path. {NEEDS}"))]
#[case::a_value_without_the_form(r#"{"value": 7}"#, NEEDS)]
#[case::a_value_the_answer_does_not_hold(r#"{"value": "/here/other.stol.json"}"#, &format!("That answer does not hold it as it is to be kept. {NEEDS}"))]
#[case::the_models_sentence(
    r#"{"value": null, "say": "Give the full path, starting with /."}"#,
    "Give the full path, starting with /."
)]
#[case::no_sentence(r#"{"value": null}"#, NEEDS)]
fn walk_checked_a_reply_that_gives_no_checked_value_is_not_taken_and_the_person_is_told_why(
    #[case] content: &str,
    #[case] said: &str,
) {
    let ran = run(answered("the tiny one near /here/tiny.stol.json"), content);
    assert_eq!(
        (
            ran.field("have"),
            ran.field("asked"),
            ran.field("question"),
            ran.field("said"),
            ran.field("complete"),
            ran.sent.len(),
        ),
        (
            json!({}),
            json!("file"),
            json!("Which file holds the weave? Give its full path."),
            json!(said),
            json!(false),
            1,
        )
    );
}

#[test]
fn walk_checked_a_listed_choice_the_model_names_need_not_be_in_the_answer() {
    let ran = run(
        json!({
            "wanted": [{"name": "colour", "question": "Which colour?", "form": "one-of", "choices": ["Red", "green"]}],
            "asked": "colour", "answered": true, "answer": "the first one",
        }),
        r#"{"value": "Red"}"#,
    );
    assert_eq!(ran.field("have"), json!({"colour": "Red"}));
}

#[test]
fn walk_caps_an_answer_over_its_bytes_is_refused_by_code_and_not_sent() {
    let ran = run(answered(&format!("it is {}", "x".repeat(495))), "");
    assert_eq!(
        ran.field("said"),
        json!(format!(
            "That answer is too long to read: keep it under 500 bytes. {NEEDS}"
        ))
    );
    assert_eq!(ran.sent.len(), 0);
}

#[test]
fn walk_caps_an_answer_at_its_bytes_is_sent() {
    let ran = run(answered(&format!("it is {}", "x".repeat(494))), "Done.");
    assert_eq!(ran.sent.len(), 1);
}

/// A record asked for one of twelve long choices, with a question sized so
/// that the prompt and what the model would be handed beside it are `over`
/// bytes over the prompt's cap when the answer is `maybe`.
fn long_choices(over: usize) -> Value {
    let choices = vec!["c".repeat(100); 12];
    let fixed = PROMPT.len()
        + "Fact: c\nQuestion asked: \nForm: exactly one of: \nThe person's answer:\nmaybe".len()
        + choices.join(", ").len();
    json!({
        "wanted": [{"name": "c", "question": "?".repeat(2000 + over - fixed), "form": "one-of", "choices": choices}],
        "asked": "c", "answered": true, "answer": "maybe",
    })
}

#[test]
fn walk_caps_a_prompt_over_its_bytes_is_refused_by_code_and_not_sent() {
    let ran = run(long_choices(1), "");
    assert!(
        ran.field("said")
            .as_str()
            .expect("said")
            .starts_with("That answer is too long to read: keep it under 500 bytes. "),
    );
    assert_eq!(ran.sent.len(), 0);
}

#[test]
fn walk_caps_a_prompt_at_its_bytes_is_sent() {
    let ran = run(long_choices(0), "Done.");
    assert_eq!(
        ran.body()["messages"][1]["content"].as_str().map(str::len),
        Some(2000 - PROMPT.len())
    );
}

#[test]
fn walk_caps_an_empty_answer_is_refused_by_code_and_not_sent() {
    let ran = run(answered("  \n "), "");
    assert_eq!(
        ran.field("said"),
        json!(format!("That answer was empty. {NEEDS}"))
    );
    assert_eq!(ran.sent.len(), 0);
}

#[rstest]
#[case::the_cost_the_host_states(Some(0.00042), 0.00042)]
#[case::the_tokens_at_the_measured_price(None, 0.000_018_576)]
fn walk_cost_a_call_is_recorded_with_its_model_its_tokens_and_its_dollars(
    #[case] stated: Option<f64>,
    #[case] dollars: f64,
) {
    let ran = run_with(
        answered("it is /here/tiny.stol.json, I think"),
        200,
        &host_says(r#"{"value": "/here/tiny.stol.json"}"#, stated),
        true,
        None,
    );
    assert_eq!(
        ran.field("cost"),
        json!({"model": "deepseek/deepseek-v4-flash", "calls": 1, "tokens_in": 230, "tokens_out": 14, "dollars": dollars})
    );
}

#[test]
fn walk_cost_a_call_is_added_to_what_the_record_cost_before() {
    let mut record = answered("it is /here/tiny.stol.json, I think");
    record["cost"] = json!({"calls": 2, "tokens_in": 400, "tokens_out": 30, "dollars": 0.5});
    let ran = run_with(record, 200, &host_says("Done.", Some(0.25)), true, None);
    assert_eq!(
        ran.field("cost"),
        json!({"model": "deepseek/deepseek-v4-flash", "calls": 3, "tokens_in": 630, "tokens_out": 44, "dollars": 0.75})
    );
}

#[test]
fn walk_cost_a_run_with_no_call_keeps_what_the_record_cost_before() {
    let mut record = answered("/here/tiny.stol.json");
    record["cost"] = json!({"calls": 2, "tokens_in": 400, "tokens_out": 30, "dollars": 0.5});
    let ran = run(record, "");
    assert_eq!(
        ran.field("cost"),
        json!({"model": "deepseek/deepseek-v4-flash", "calls": 2, "tokens_in": 400, "tokens_out": 30, "dollars": 0.5})
    );
}

#[test]
fn walk_key_an_answer_that_needs_the_model_fails_the_command_and_names_the_variable() {
    let ran = run_with(answered("the tiny one"), 200, "", false, None);
    assert_eq!(
        ran.record,
        Err(String::from(
            "no key for the model: OPENROUTER_API_KEY is not set, and this answer needs the model"
        ))
    );
    assert_eq!(ran.sent.len(), 0);
}

#[test]
fn walk_key_an_answer_fixed_text_takes_needs_no_key() {
    let ran = run_with(answered("/here/tiny.stol.json"), 200, "", false, None);
    assert_eq!(ran.field("have"), json!({"file": "/here/tiny.stol.json"}));
}

#[test]
fn walk_retry_a_host_that_asks_to_be_tried_again_is_tried_three_times_and_then_fails() {
    let ran = run_with(answered("the tiny one"), 503, "busy", true, None);
    assert_eq!(
        ran.record,
        Err(String::from(
            "the model's wire, after 3 tries: the host answered 503: busy"
        ))
    );
    assert_eq!(ran.sent.len(), 3);
}

#[test]
fn walk_retry_a_host_that_refuses_is_not_tried_again() {
    let ran = run_with(answered("the tiny one"), 401, "no", true, None);
    assert_eq!(
        ran.record,
        Err(String::from("the model's wire: the host answered 401: no"))
    );
    assert_eq!(ran.sent.len(), 1);
}

#[rstest]
#[case::not_an_object(json!(["wanted"]), "the record is not a JSON object")]
#[case::no_facts(json!({"statement": "add my weave"}), "`wanted` is a list of 1 to 20 facts")]
#[case::a_bad_fact(json!({"wanted": [{"name": "a"}]}), "`wanted[0]`: `question` is 1 to 300 bytes on one line")]
fn walk_wanted_a_record_that_names_no_facts_to_ask_for_fails_the_command(
    #[case] record: Value,
    #[case] why: &str,
) {
    let ran = run(record, "");
    assert_eq!(ran.record, Err(why.to_owned()));
}

#[test]
fn walk_job_a_record_that_names_no_facts_takes_the_jobs() {
    let job = json!({"why": "Add a weave.", "wanted": wanted()});
    let ran = run_with(
        json!({"statement": "add my weave"}),
        200,
        "",
        true,
        Some(&job),
    );
    assert_eq!(
        (
            ran.field("wanted"),
            ran.field("asked"),
            ran.field("statement")
        ),
        (wanted(), json!("file"), json!("add my weave"))
    );
}

#[test]
fn walk_job_a_record_that_names_its_facts_keeps_them() {
    let job = json!({"wanted": [{"name": "port", "question": "Which port?", "form": "port"}]});
    let ran = run_with(json!({"wanted": wanted()}), 200, "", true, Some(&job));
    assert_eq!(
        (ran.field("wanted"), ran.field("asked")),
        (wanted(), json!("file"))
    );
}

#[test]
fn walk_have_a_fact_whose_value_fails_its_form_and_a_fact_not_wanted_are_not_kept() {
    let ran = run(
        json!({"wanted": wanted(), "have": {"file": "/nowhere/tiny.stol.json", "name": " Tiny ", "port": 80}}),
        "",
    );
    assert_eq!(
        (ran.field("have"), ran.field("asked")),
        (json!({"name": "Tiny"}), json!("file"))
    );
}

#[rstest]
#[case::not_marked_answered(json!({"wanted": wanted(), "asked": "file", "answered": false, "answer": "the tiny one"}))]
#[case::answered_is_no_boolean(json!({"wanted": wanted(), "asked": "file", "answered": "true", "answer": "the tiny one"}))]
#[case::no_fact_was_asked(json!({"wanted": wanted(), "answered": true, "answer": "the tiny one"}))]
#[case::the_fact_asked_is_not_wanted(json!({"wanted": wanted(), "asked": "port", "answered": true, "answer": "the tiny one"}))]
#[case::the_fact_asked_is_already_held(json!({"wanted": wanted(), "have": {"file": "/here/tiny.stol.json"}, "asked": "file", "answered": true, "answer": "the tiny one"}))]
#[case::the_answer_is_no_text(json!({"wanted": wanted(), "asked": "file", "answered": true, "answer": 7}))]
fn walk_order_an_answer_that_is_not_the_answer_to_the_fact_asked_is_dropped_unread(
    #[case] record: Value,
) {
    let ran = run(record, r#"{"value": "/here/tiny.stol.json"}"#);
    assert_eq!(
        (
            ran.field("answer"),
            ran.field("answered"),
            ran.field("said"),
            ran.field("have").get("name").cloned(),
            ran.sent.len(),
        ),
        (Value::Null, json!(false), Value::Null, None, 0)
    );
}
