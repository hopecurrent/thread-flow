// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The chat completions adapter (`src/wire/chat.rs`): the contract every
//! adapter keeps, the request it builds from a profile, and the turn it reads
//! from a recorded answer.

mod common;

use common::{PROFILE, call, contract};
use rstest::rstest;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use thread_flow_inference::{
    Adapters, Api, EffortField, Ending, Failed, Message, Model, Part, Preferences, Profile,
    Providers, Quirks, Reasoning, Recorded, Role, Sampling, Shape, Stop, ToolCall, ToolDef, Turn,
    Wire,
};

const ANSWER: &str = include_str!("recordings/openrouter-answer.json");

/// An answer whose words are JSON, for a call that asks for a schema.
const JSON_ANSWER: &str = r#"{"choices":[{"finish_reason":"stop","message":{"content":"{\"ready\":true}"}}],"usage":{"prompt_tokens":4,"completion_tokens":2}}"#;

fn quirks() -> Quirks {
    Quirks {
        streams: true,
        temperature: true,
        json_schema: true,
        preferences: true,
        ..Quirks::default()
    }
}

fn profile() -> Profile {
    Profile {
        name: String::from(PROFILE),
        base_url: String::from("https://openrouter.ai/api/v1"),
        api: Api::ChatCompletions,
        models: vec![String::from("small")],
        key_env: vec![String::from("OPENROUTER_API_KEY")],
        base_env: Vec::new(),
        quirks: quirks(),
        keep_alive: None,
        context_from: None,
    }
}

fn keys() -> BTreeMap<String, String> {
    BTreeMap::from([(String::from(PROFILE), String::from("sk-test"))])
}

fn answering(status: u16, body: &str) -> (Arc<Recorded>, Adapters) {
    let wire = Arc::new(Recorded::answering(status, body));
    let chat = Adapters::new(wire.clone(), vec![profile()], keys());
    (wire, chat)
}

/// Every adapter passes the crate's one contract suite (`INF-contract`).
#[test]
fn the_chat_adapter_keeps_the_contract_every_adapter_keeps() {
    let (_wire, chat) = answering(200, ANSWER);
    contract(&chat, call());
}

#[test]
fn the_request_goes_to_the_profiles_chat_completions_with_its_key() {
    let (wire, chat) = answering(200, ANSWER);
    futures::executor::block_on(chat.call(call(), Stop::new())).expect("a turn");
    let sent = wire.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url, "https://openrouter.ai/api/v1/chat/completions");
    assert!(sent[0].headers.contains(&(
        String::from("authorization"),
        String::from("Bearer sk-test")
    )));
}

/// One call gives back one turn, carrying the usage the host stated and no guessed one
/// (`INF-call`, `INF-usage`).
#[test]
fn the_turn_carries_what_the_recorded_answer_said() {
    let (_wire, chat) = answering(200, ANSWER);
    let got = futures::executor::block_on(chat.call(call(), Stop::new())).expect("a turn");
    assert_eq!(got.text.as_deref(), Some("Done."));
    assert_eq!(got.ended, Ending::Stop);
    assert_eq!(got.usage.input, 128);
    assert_eq!(got.usage.cached_input, 64);
    assert_eq!(got.usage.output, 3);
    assert_eq!(got.usage.cost, Some(0.00042));
    assert_eq!(got.usage.provider.as_deref(), Some("Anthropic"));
}

#[test]
fn a_tool_call_comes_back_with_its_arguments_as_json() {
    let body = json!({
        "choices": [{"finish_reason": "tool_calls", "message": {"content": null, "tool_calls": [
            {"id": "call_1", "type": "function",
             "function": {"name": "read", "arguments": "{\"path\":\"/tmp/a\"}"}}
        ]}}],
        "usage": {"prompt_tokens": 9, "completion_tokens": 2}
    })
    .to_string();
    let (_wire, chat) = answering(200, &body);
    let got = futures::executor::block_on(chat.call(call(), Stop::new())).expect("a turn");
    assert_eq!(got.ended, Ending::Tool);
    assert_eq!(
        got.tool_calls,
        vec![ToolCall {
            id: String::from("call_1"),
            name: String::from("read"),
            arguments: json!({"path": "/tmp/a"}),
        }]
    );
}

#[test]
fn the_request_carries_the_tools_the_schema_the_sampling_and_the_preferences() {
    let (wire, chat) = answering(200, JSON_ANSWER);
    let mut asking = call();
    asking.tools = vec![ToolDef {
        name: String::from("read"),
        purpose: String::from("read a file"),
        arguments: json!({"type": "object"}),
    }];
    asking.shape = Shape::Json {
        schema: json!({"type": "object"}),
    };
    asking.sampling = Sampling {
        temperature: Some(0.2),
        max_tokens: Some(64),
        stop: vec![String::from("\n\n")],
        reasoning: None,
    };
    asking.preferences = Preferences {
        only: vec![String::from("anthropic")],
        first: vec![String::from("anthropic")],
        zdr: true,
        ..Preferences::default()
    };
    futures::executor::block_on(chat.call(asking, Stop::new())).expect("a turn");
    let body: Value = serde_json::from_str(&wire.sent()[0].body).expect("json");
    assert_eq!(body["temperature"], json!(0.2));
    assert_eq!(body["max_tokens"], json!(64));
    assert_eq!(body["stop"], json!(["\n\n"]));
    assert_eq!(body["tools"][0]["function"]["name"], json!("read"));
    assert_eq!(
        body["response_format"]["json_schema"]["strict"],
        json!(true)
    );
    assert_eq!(body["provider"]["only"], json!(["anthropic"]));
    assert_eq!(body["provider"]["zdr"], json!(true));
}

#[rstest]
#[case::set(Some("30m"), Some(json!("30m")))]
#[case::not_set(None, None)]
/// A host on the device keeps its model loaded as long as the profile says,
/// and a profile that says nothing sends no field.
fn the_request_carries_how_long_to_keep_the_model_only_when_the_profile_says(
    #[case] keep_alive: Option<&str>,
    #[case] sent: Option<Value>,
) {
    let mut keeping = profile();
    keeping.keep_alive = keep_alive.map(str::to_owned);
    let wire = Arc::new(Recorded::answering(200, ANSWER));
    let chat = Adapters::new(wire.clone(), vec![keeping], keys());
    futures::executor::block_on(chat.call(call(), Stop::new())).expect("a turn");
    let body: Value = serde_json::from_str(&wire.sent()[0].body).expect("json");
    assert_eq!(body.get("keep_alive").cloned(), sent);
}

#[test]
fn a_profile_that_takes_no_schema_refuses_a_json_call_with_words() {
    let mut quiet = profile();
    quiet.quirks.json_schema = false;
    let wire = Arc::new(Recorded::answering(200, ANSWER));
    let chat = Adapters::new(wire, vec![quiet], keys());
    let mut asking = call();
    asking.shape = Shape::Json {
        schema: json!({"type": "object"}),
    };
    let got = futures::executor::block_on(chat.call(asking, Stop::new()));
    assert!(matches!(got, Err(Failed::Refused(_))));
}

#[test]
fn the_request_asks_for_no_reasoning_and_one_json_object_when_the_call_says() {
    let (wire, chat) = answering(200, ANSWER);
    let mut asking = call();
    asking.shape = Shape::Object;
    asking.sampling.reasoning = Some(Reasoning::None);
    futures::executor::block_on(chat.call(asking, Stop::new())).expect("a turn");
    let body: Value = serde_json::from_str(&wire.sent()[0].body).expect("json");
    assert_eq!(
        (body["reasoning"].clone(), body["response_format"].clone()),
        (json!({"effort": "none"}), json!({"type": "json_object"}))
    );
}

#[test]
fn a_call_that_states_no_reasoning_writes_none_and_an_object_answer_stays_text() {
    let (wire, chat) = answering(200, JSON_ANSWER);
    let mut asking = call();
    asking.shape = Shape::Object;
    let got = futures::executor::block_on(chat.call(asking, Stop::new())).expect("a turn");
    let body: Value = serde_json::from_str(&wire.sent()[0].body).expect("json");
    assert_eq!(
        (body.get("reasoning"), got.json, got.text.as_deref()),
        (None, None, Some(r#"{"ready":true}"#))
    );
}

#[test]
fn a_profile_the_adapter_does_not_hold_is_a_fatal_with_words() {
    let (_wire, chat) = answering(200, ANSWER);
    let mut asking = call();
    asking.model = Model {
        profile: String::from("nowhere"),
        model: String::from("small"),
    };
    let got = futures::executor::block_on(chat.call(asking, Stop::new()));
    let why = got.expect_err("a failure");
    assert!(matches!(why, Failed::Fatal(_)));
    assert!(why.why().contains("nowhere"));
}

#[rstest]
#[case(408, "no", Failed::passing(""))]
#[case(429, "slow down", Failed::passing(""))]
#[case(500, "no", Failed::passing(""))]
#[case(503, "no", Failed::passing(""))]
#[case(401, "no", Failed::Fatal(String::new()))]
#[case(403, "flagged", Failed::Refused(String::new()))]
#[case(402, "pay us", Failed::Quota(String::new()))]
#[case(429, "insufficient quota", Failed::Quota(String::new()))]
#[case(413, "no", Failed::ContextTooLarge(String::new()))]
#[case(
    400,
    "maximum context length is 8192",
    Failed::ContextTooLarge(String::new())
)]
#[case(422, "the prompt is too long", Failed::ContextTooLarge(String::new()))]
#[case(404, "no such model", Failed::Refused(String::new()))]
#[case(418, "no", Failed::Refused(String::new()))]
fn a_status_and_its_words_become_the_reason_a_caller_can_act_on(
    #[case] status: u16,
    #[case] body: &str,
    #[case] want: Failed,
) {
    let (_wire, chat) = answering(status, body);
    let got = futures::executor::block_on(chat.call(call(), Stop::new()));
    let why = got.expect_err("a failure");
    assert_eq!(
        std::mem::discriminant(&why),
        std::mem::discriminant(&want),
        "{status} became {why:?}"
    );
}

#[test]
fn a_host_that_names_how_long_to_wait_says_so_in_the_reason() {
    let wire = Arc::new(Recorded::with_headers(
        429,
        vec![(String::from("retry-after"), String::from("30"))],
        "slow down",
    ));
    let chat = Adapters::new(wire, vec![profile()], keys());
    let got = futures::executor::block_on(chat.call(call(), Stop::new()));
    let why = got.expect_err("a failure");
    assert!(why.again_may_answer());
    assert!(why.why().contains("30 seconds"), "{}", why.why());
    assert!(
        matches!(why, Failed::Retryable { after: Some(after), .. } if after == Duration::from_secs(30))
    );
}

/// The turn of a call that asks for JSON, when the host answers `body`.
fn json_turn(body: &str) -> Turn {
    let (_wire, chat) = answering(200, body);
    let mut asking = call();
    asking.shape = Shape::Json {
        schema: json!({"type": "object"}),
    };
    futures::executor::block_on(chat.call(asking, Stop::new())).expect("a turn")
}

/// The host answered and bills it, so the turn comes back with what it used
/// (`INF-usage`).
#[test]
fn an_answer_that_is_not_the_json_asked_for_still_says_what_it_used() {
    let body = r#"{"choices":[{"finish_reason":"stop","message":{"content":"Yes, it is."}}],"usage":{"prompt_tokens":4,"cost":0.5}}"#;
    let got = json_turn(body);
    assert_eq!((got.json, got.usage.cost), (None, Some(0.5)));
}

#[rstest]
#[case::in_the_body(r#"{"error":{"code":429,"message":"slow down"}}"#)]
#[case::in_the_choice(r#"{"choices":[{"error":{"code":502,"message":"gone"}}]}"#)]
fn a_fault_named_in_a_reply_of_200_is_the_fault_it_names(#[case] body: &str) {
    let (_wire, chat) = answering(200, body);
    let got = futures::executor::block_on(chat.call(call(), Stop::new()));
    assert!(got.expect_err("a failure").again_may_answer());
}

#[test]
fn a_body_that_names_the_context_is_a_context_too_large() {
    let (_wire, chat) = answering(400, "the context is too long for this model");
    let got = futures::executor::block_on(chat.call(call(), Stop::new()));
    assert!(matches!(got, Err(Failed::ContextTooLarge(_))));
}

#[test]
fn a_reason_keeps_the_hosts_words_short() {
    let long = "x".repeat(5_000);
    let (_wire, chat) = answering(500, &long);
    let got = futures::executor::block_on(chat.call(call(), Stop::new()));
    let why = got.expect_err("a failure");
    assert!(why.why().len() < 400, "a log line stays one line");
}

#[test]
fn a_body_that_is_no_json_is_refused_with_words() {
    let (_wire, chat) = answering(200, "not json");
    let got = futures::executor::block_on(chat.call(call(), Stop::new()));
    assert!(matches!(got, Err(Failed::Refused(_))));
}

#[test]
fn a_tool_result_goes_as_the_wire_expects_it() {
    let (wire, chat) = answering(200, ANSWER);
    let mut asking = call();
    asking.messages.push(Message {
        role: Role::Tool,
        parts: vec![Part::Result {
            call: String::from("call_1"),
            content: String::from("a file"),
            error: false,
        }],
    });
    futures::executor::block_on(chat.call(asking, Stop::new())).expect("a turn");
    let body: Value = serde_json::from_str(&wire.sent()[0].body).expect("json");
    assert_eq!(body["messages"][1]["role"], json!("tool"));
    assert_eq!(body["messages"][1]["tool_call_id"], json!("call_1"));
}

#[test]
fn a_json_shape_reads_the_answers_json() {
    let body = json!({
        "choices": [{"finish_reason": "stop", "message": {"content": "{\"ready\": true}"}}],
        "usage": {"prompt_tokens": 4, "completion_tokens": 2}
    })
    .to_string();
    let got = json_turn(&body);
    assert_eq!(got.json, Some(json!({"ready": true})));
}

#[test]
fn the_adapter_reaches_a_host_through_a_transport_a_test_hands_in() {
    let wire: Arc<dyn Wire> = Arc::new(Recorded::answering(200, ANSWER));
    let chat = Adapters::new(wire, vec![profile()], keys());
    let got = futures::executor::block_on(chat.call(call(), Stop::new())).expect("a turn");
    assert_eq!(got.text.as_deref(), Some("Done."));
}

/// A turn carries the usage the host stated, however the host names its cached input,
/// and never a guess (`INF-usage`).
#[rstest]
#[case(r#"{"prompt_tokens_details":{"cached_tokens":64}}"#, 64)]
#[case(r#"{"prompt_cache_hit_tokens":32}"#, 32)]
#[case(r#"{"cache_read_input_tokens":16}"#, 16)]
#[case(r#"{}"#, 0)]
fn a_host_names_its_cached_input_its_own_way(#[case] usage: &str, #[case] cached: u64) {
    let body = format!(
        r#"{{"choices":[{{"finish_reason":"stop","message":{{"content":"ok"}}}}],"usage":{usage}}}"#
    );
    let (_wire, chat) = answering(200, &body);
    let got = futures::executor::block_on(chat.call(call(), Stop::new())).expect("a turn");
    assert_eq!(got.usage.cached_input, cached);
}

/// A reply of `gpt-oss:20b`, recorded from Ollama 0.35 on 2026-12-18: its
/// reasoning in `message.reasoning`, its answer in `message.content`.
const OLLAMA_REASONING: &str = include_str!("recordings/ollama-reasoning.json");

/// A reply as llama.cpp's server writes it with `--reasoning-format deepseek`:
/// the reasoning in `message.reasoning_content` (its `tools/server/README.md`).
const LLAMACPP_REASONING: &str = r#"{"choices":[{"finish_reason":"stop","index":0,"message":{"role":"assistant","content":"Hello there, friend.","reasoning_content":"Three words, a greeting."}}],"created":1797614901,"model":"qwen3-4b","system_fingerprint":"b7000-llama","object":"chat.completion","usage":{"completion_tokens":14,"prompt_tokens":20,"total_tokens":34},"id":"chatcmpl-llama"}"#;

/// A reply's reasoning is read into the turn's thought, apart from its
/// answer, and never as the answer (`INF-thought`).
#[rstest]
#[case::ollama(
    OLLAMA_REASONING,
    "Hey there, buddy!",
    "Need three words greeting. \"Hey there buddy\"."
)]
#[case::llamacpp(LLAMACPP_REASONING, "Hello there, friend.", "Three words, a greeting.")]
fn a_replys_reasoning_is_its_thought_and_not_its_answer(
    #[case] body: &str,
    #[case] answer: &str,
    #[case] thought: &str,
) {
    let (_wire, chat) = answering(200, body);

    let got = futures::executor::block_on(chat.call(call(), Stop::new())).expect("a turn");

    assert_eq!(
        (got.text.as_deref(), got.thought.as_deref()),
        (Some(answer), Some(thought))
    );
}

/// A reply of `gpt-oss:20b`, recorded from Ollama 0.35 on 2026-12-18 with
/// `max_tokens` 16: it reasoned through its whole cap and wrote no answer.
const OLLAMA_REASONING_ONLY: &str = include_str!("recordings/ollama-reasoning-only.json");

/// A reply with no answer text and no tool call is a failure that says so,
/// never an empty turn (`INF-empty`).
#[rstest]
#[case::reasoned_to_the_cap(OLLAMA_REASONING_ONLY, "token limit")]
#[case::said_nothing(
    r#"{"choices":[{"index":0,"finish_reason":"stop","message":{"role":"assistant","content":null}}],"usage":{"prompt_tokens":4,"completion_tokens":0}}"#,
    "no answer text"
)]
fn a_reply_with_no_answer_text_is_an_empty_failure_that_says_why(
    #[case] body: &str,
    #[case] says: &str,
) {
    let (_wire, chat) = answering(200, body);

    let got = futures::executor::block_on(chat.call(call(), Stop::new()));

    let why = got.expect_err("a failure");
    assert_eq!(
        (matches!(why, Failed::Empty(_)), why.why().contains(says)),
        (true, true),
        "{why:?}"
    );
}

/// A reply of `gpt-oss:20b`, recorded from Ollama 0.35 on 2026-12-18 with
/// `max_tokens` 60 and low effort: its story stops at the cap.
const OLLAMA_CUT_OFF: &str = include_str!("recordings/ollama-cut-off.json");

/// A reply that ended at its token limit comes back with its text, and the
/// turn says it was cut off; a `finish_reason` the OpenAPI document does not
/// name is an ending of its own and no failure (`INF-finish`).
#[rstest]
#[case::cut_off(OLLAMA_CUT_OFF, Ending::Length)]
#[case::deprecated_function_call(
    r#"{"choices":[{"index":0,"finish_reason":"function_call","message":{"role":"assistant","content":"Reading it."}}]}"#,
    Ending::Tool
)]
#[case::unknown(
    r#"{"id":"gen-1","provider":"Example","choices":[{"index":0,"finish_reason":"end_turn","native_finish_reason":"end_turn","message":{"role":"assistant","content":"Done."}}]}"#,
    Ending::Other
)]
fn a_finish_reason_says_how_the_turn_ended(#[case] body: &str, #[case] ended: Ending) {
    let (_wire, chat) = answering(200, body);

    let got = futures::executor::block_on(chat.call(call(), Stop::new())).expect("a turn");

    assert_eq!((got.ended, got.text.is_some()), (ended, true));
}

/// A refusal, a content filter, and a fault the host met while answering each
/// end without a turn, as the kind a caller can act on (`INF-finish`).
#[rstest]
#[case::refusal(
    r#"{"id":"chatcmpl-1","object":"chat.completion","created":1797614901,"model":"gpt-4o-2024-08-06","choices":[{"index":0,"message":{"role":"assistant","content":null,"refusal":"I'm sorry, I can't help with that.","annotations":[]},"logprobs":null,"finish_reason":"stop"}],"usage":{"prompt_tokens":20,"completion_tokens":9,"total_tokens":29},"service_tier":"default"}"#,
    Failed::Refused(String::new()),
    "I'm sorry"
)]
#[case::content_filter(
    r#"{"id":"chatcmpl-2","object":"chat.completion","created":1797614901,"model":"gpt-4o-2024-08-06","choices":[{"index":0,"message":{"role":"assistant","content":null,"refusal":null},"logprobs":null,"finish_reason":"content_filter"}],"usage":{"prompt_tokens":20,"completion_tokens":0,"total_tokens":20}}"#,
    Failed::Refused(String::new()),
    "content filter"
)]
#[case::error(
    r#"{"id":"gen-2","provider":"Example","model":"example/model","choices":[{"index":0,"finish_reason":"error","native_finish_reason":"error","message":{"role":"assistant","content":"Half an ans"}}]}"#,
    Failed::passing(""),
    "fault"
)]
fn a_refusal_a_filter_or_a_fault_ends_without_a_turn(
    #[case] body: &str,
    #[case] want: Failed,
    #[case] says: &str,
) {
    let (_wire, chat) = answering(200, body);

    let got = futures::executor::block_on(chat.call(call(), Stop::new()));

    let why = got.expect_err("a failure");
    assert_eq!(
        (std::mem::discriminant(&why), why.why().contains(says)),
        (std::mem::discriminant(&want), true),
        "{why:?}"
    );
}

/// A profile's reasoning effort goes in the field the profile names, for a
/// call that states none; the call's own effort wins, and a profile that
/// states none sends what the call says (`INF-effort`).
#[rstest]
#[case::profiles_effort_in_reasoning_effort(
    Some(Reasoning::Low),
    EffortField::ReasoningEffort,
    None,
    json!({"reasoning_effort": "low"})
)]
#[case::calls_effort_wins(
    Some(Reasoning::Low),
    EffortField::ReasoningEffort,
    Some(Reasoning::None),
    json!({"reasoning_effort": "none"})
)]
#[case::openrouters_object(
    Some(Reasoning::Low),
    EffortField::Reasoning,
    None,
    json!({"reasoning": {"effort": "low"}})
)]
#[case::unset_sends_nothing(None, EffortField::Reasoning, None, json!({}))]
fn a_profiles_effort_goes_in_the_field_its_host_takes(
    #[case] effort: Option<Reasoning>,
    #[case] field: EffortField,
    #[case] asked: Option<Reasoning>,
    #[case] sent: Value,
) {
    let mut reasoning = profile();
    reasoning.quirks.effort = effort;
    reasoning.quirks.effort_field = field;
    let wire = Arc::new(Recorded::answering(200, ANSWER));
    let chat = Adapters::new(wire.clone(), vec![reasoning], keys());
    let mut asking = call();
    asking.sampling.reasoning = asked;

    futures::executor::block_on(chat.call(asking, Stop::new())).expect("a turn");

    let body: Value = serde_json::from_str(&wire.sent()[0].body).expect("json");
    let effort: serde_json::Map<String, Value> = ["reasoning", "reasoning_effort"]
        .iter()
        .filter_map(|key| Some(((*key).to_owned(), body.get(*key)?.clone())))
        .collect();
    assert_eq!(Value::Object(effort), sent);
}
