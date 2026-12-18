// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A streamed answer (`src/wire/chat.rs`, `INF-stream`): a caller that asks
//! for the pieces of a host that streams hears each piece of the words as it
//! comes, and still gets the whole turn; a caller that does not ask, or a host
//! that does not stream, is answered whole. The answers are Ollama's, recorded
//! once from `gpt-oss:20b`.

mod common;

use common::{PROFILE, call};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use thread_flow_inference::{
    Adapters, Api, Ending, Hear, Profile, Providers, Quirks, Recorded, Stop, ToolCall, Turn,
};

/// A streamed answer of words, with its usage in the last piece.
const WORDS: &str = include_str!("recordings/ollama-stream.txt");

/// A streamed answer that calls one tool.
const TOOL: &str = include_str!("recordings/ollama-stream-tool.txt");

/// A host on the device that streams when `streams` says.
fn profile(streams: bool) -> Profile {
    Profile {
        name: String::from(PROFILE),
        base_url: String::from("http://127.0.0.1:11434/v1"),
        api: Api::ChatCompletions,
        models: Vec::new(),
        key_env: Vec::new(),
        base_env: Vec::new(),
        quirks: Quirks {
            streams,
            temperature: true,
            json_schema: true,
            preferences: false,
            ..Quirks::default()
        },
        keep_alive: None,
        context_from: None,
    }
}

/// The adapter over a recording of `body`, the recording, and the pieces a
/// caller heard.
fn heard(streams: bool, body: &str) -> (Arc<Recorded>, Adapters, Arc<Mutex<Vec<String>>>, Hear) {
    let wire = Arc::new(Recorded::answering(200, body));
    let adapters = Adapters::new(wire.clone(), vec![profile(streams)], BTreeMap::new());
    let pieces = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&pieces);
    let hear: Hear = Arc::new(move |piece: &str| {
        kept.lock().expect("the lock").push(piece.to_owned());
    });
    (wire, adapters, pieces, hear)
}

fn body_of(wire: &Recorded) -> Value {
    serde_json::from_str(&wire.sent()[0].body).expect("the request is JSON")
}

/// Each piece of the words is heard as it comes, and together they are the
/// turn's words; the turn says what it used and how it ended.
#[test]
fn a_streamed_answer_is_heard_piece_by_piece_and_comes_back_whole() {
    let (wire, adapters, pieces, hear) = heard(true, WORDS);

    let turn = futures::executor::block_on(adapters.call_heard(call(), Stop::new(), hear))
        .expect("a turn");

    let pieces = pieces.lock().expect("the lock").clone();
    assert!(
        pieces.len() > 1,
        "the words came in {} pieces",
        pieces.len()
    );
    assert_eq!(Some(pieces.concat()), turn.text);
    assert_eq!(
        turn.thought.as_deref(),
        Some("User wants a greeting in three words. Just respond.")
    );
    assert_eq!(
        (turn.ended, turn.usage.input, turn.usage.output),
        (Ending::Stop, 73, 28)
    );
    assert_eq!(
        (
            body_of(&wire)["stream"].clone(),
            body_of(&wire)["stream_options"].clone()
        ),
        (json!(true), json!({"include_usage": true}))
    );
}

/// A streamed tool call is put together from its pieces, and a turn of tool
/// calls alone has no words to hear.
#[test]
fn a_streamed_tool_call_comes_back_whole_with_no_words_heard() {
    let (_wire, adapters, pieces, hear) = heard(true, TOOL);

    let turn = futures::executor::block_on(adapters.call_heard(call(), Stop::new(), hear))
        .expect("a turn");

    assert_eq!(
        turn,
        Turn {
            text: None,
            thought: Some(String::from("We need to read file.")),
            tool_calls: vec![ToolCall {
                id: String::from("call_nikmagxe"),
                name: String::from("read"),
                arguments: json!({"path": "notes.md"}),
            }],
            json: None,
            typed: None,
            usage: thread_flow_inference::Usage {
                input: 127,
                output: 28,
                ..thread_flow_inference::Usage::default()
            },
            ended: Ending::Tool,
        }
    );
    assert!(pieces.lock().expect("the lock").is_empty());
}

/// A host whose profile does not stream is asked for the whole answer, and
/// nothing is heard.
#[test]
fn a_host_that_does_not_stream_is_answered_whole() {
    let (wire, adapters, pieces, hear) =
        heard(false, include_str!("recordings/openrouter-answer.json"));

    futures::executor::block_on(adapters.call_heard(call(), Stop::new(), hear)).expect("a turn");

    assert_eq!(body_of(&wire)["stream"], json!(false));
    assert!(pieces.lock().expect("the lock").is_empty());
}

/// A caller that does not ask for the pieces, such as a small job that needs
/// its whole JSON, is answered whole by a host that streams.
#[test]
fn a_call_that_asks_for_no_pieces_is_answered_whole() {
    let (wire, adapters, _pieces, _hear) =
        heard(true, include_str!("recordings/openrouter-answer.json"));

    futures::executor::block_on(adapters.call(call(), Stop::new())).expect("a turn");

    assert_eq!(body_of(&wire)["stream"], json!(false));
}

/// A streamed reply that answers with a status of failure is the reason that
/// status names, as a whole reply's is.
#[test]
fn a_streamed_call_the_host_refuses_is_the_reason_it_names() {
    let wire = Arc::new(Recorded::answering(
        500,
        r#"{"error":"the model fell over"}"#,
    ));
    let adapters = Adapters::new(wire, vec![profile(true)], BTreeMap::new());

    let got =
        futures::executor::block_on(adapters.call_heard(call(), Stop::new(), Arc::new(|_| {})));

    assert!(matches!(
        got,
        Err(thread_flow_inference::Failed::Retryable { .. })
    ));
}
