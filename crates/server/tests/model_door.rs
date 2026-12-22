// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The model door (`specs/13-model-door.md`): what it sends for a small job,
//! what it does when a provider asks for a wait, and how it says no. The
//! clock of every wait is the test's, so no test waits.

#[path = "common/replay.rs"]
mod replay;

use rstest::rstest;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use thread_flow_inference::{
    Call, Ending, Failed, FakeProviders, Reply, Request, Sampling, Shape, Stop, Turn, Usage, Wire,
};
use thread_flow_persistence::MemoryStore;
use thread_flow_server::model_door::{
    Job, ModelDoor, Refusal, declared_context, ollama_declared, registered, too_small,
};
use thread_flow_server::registry;

/// The time now, in every test.
fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_797_000_000)
}

/// The turn a model gives that says `text`, as JSON when it is.
fn said(text: &str) -> Turn {
    Turn {
        text: Some(text.to_owned()),
        thought: None,
        tool_calls: Vec::new(),
        json: serde_json::from_str(text).ok(),
        typed: None,
        usage: Usage::default(),
        ended: Ending::Stop,
    }
}

fn wait(secs: Option<u64>) -> Failed {
    Failed::Retryable {
        why: String::from("slow down"),
        after: secs.map(Duration::from_secs),
    }
}

/// A door to a host that answers `script`, and the host.
fn door(script: Vec<Result<Turn, Failed>>) -> (ModelDoor, Arc<FakeProviders>) {
    let host = Arc::new(FakeProviders::new());
    script.into_iter().for_each(|one| host.then(one));
    let reached = Arc::clone(&host);
    let door = ModelDoor::new(
        Arc::new(move |_| Ok(Arc::clone(&reached) as _)),
        Arc::new(now),
    );
    (door, host)
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": { "ready": { "type": "boolean" } },
        "required": ["ready"],
        "additionalProperties": false,
    })
}

/// The model of a character, `model` at `provider`.
fn character(provider: &str, model: &str) -> thread_flow_ports::host::Model {
    thread_flow_ports::host::Model {
        provider: provider.to_owned(),
        model: model.to_owned(),
    }
}

/// A small job of a character on a hosted model.
fn job() -> Job {
    of(&character("openrouter", "deepseek/deepseek-v4-flash"))
}

/// A small job asked of `model`.
fn of(model: &thread_flow_ports::host::Model) -> Job {
    Job::new(
        model,
        "Say whether the card is ready.",
        "It is.",
        schema(),
        200,
        50,
    )
    .expect("a job")
}

/// A turn of a run that names `model` at the openrouter profile.
fn turn() -> Call {
    Call {
        model: thread_flow_inference::Model {
            profile: String::from("openrouter"),
            model: String::from("any/model"),
        },
        messages: Vec::new(),
        tools: Vec::new(),
        shape: Shape::Text,
        sampling: Sampling::default(),
        preferences: thread_flow_inference::Preferences::default(),
    }
}

/// A transport that answers `replies` in order and keeps what it was sent.
struct Kept {
    replies: Mutex<VecDeque<Reply>>,
    sent: Mutex<Vec<Request>>,
}

impl Wire for Kept {
    fn post(&self, asked: Request) -> futures::future::BoxFuture<'_, Result<Reply, String>> {
        self.sent.lock().expect("the lock").push(asked);
        let next = self.replies.lock().expect("the lock").pop_front();
        Box::pin(async move { next.ok_or_else(|| String::from("nothing more to answer")) })
    }
}

/// A door over the shipped profiles and `env`, and the transport it uses.
fn shipped(env: &'static [(&'static str, &'static str)]) -> (ModelDoor, Arc<Kept>) {
    let wire = Arc::new(Kept {
        replies: Mutex::new(VecDeque::from([Reply {
            status: 200,
            headers: Vec::new(),
            body: json!({"choices": [{"message": {"content": "{\"ready\":true}"}}]}).to_string(),
        }])),
        sent: Mutex::new(Vec::new()),
    });
    let held = registry::load(&MemoryStore::new()).expect("the shipped profiles");
    let reach = registered(
        Arc::new(Mutex::new(held)),
        Arc::clone(&wire) as _,
        Arc::new(move |name| {
            env.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }),
        PathBuf::from("/the data/env"),
    );
    (ModelDoor::new(reach, Arc::new(now)), wire)
}

/// The instructions go first and the input last, to the character's model,
/// with no reasoning, the cheapest provider under the price, and one that
/// keeps nothing (`DOOR-order`, `DOOR-job`, `DOOR-price`).
#[tokio::test]
async fn a_small_job_goes_out_as_kept() {
    let (door, wire) = shipped(&[("OPENROUTER_API_KEY", "a-test-key")]);

    let got = door.job(job()).await;

    assert_eq!(got, Ok(json!({"ready": true})));
    let sent = wire.sent.lock().expect("the lock").remove(0);
    let body: Value = serde_json::from_str(&sent.body).expect("the body is JSON");
    assert_eq!(
        body,
        json!({
            "model": "deepseek/deepseek-v4-flash",
            "messages": [
                {"role": "system", "content": "Say whether the card is ready."},
                {"role": "user", "content": "It is."},
            ],
            "stream": false,
            "temperature": 0.0,
            "max_tokens": 50,
            "reasoning": {"effort": "none"},
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": "answer", "schema": schema(), "strict": true},
            },
            "provider": {
                "zdr": true,
                "sort": "price",
                "max_price": {"prompt": 0.1, "completion": 0.3},
                "require_parameters": true,
            },
        })
    );
}

/// A job of a character on a model on the device goes to that model on the
/// device, with no key, and nothing goes to a hosted provider (`DOOR-job`).
#[tokio::test]
async fn a_job_of_a_character_on_the_device_stays_on_the_device() {
    let (door, wire) = shipped(&[]);

    let got = door.job(of(&character("ollama", "qwen3:8b"))).await;

    let sent = wire.sent.lock().expect("the lock").clone();
    let bodies: Vec<Value> = sent
        .iter()
        .map(|one| serde_json::from_str(&one.body).expect("the body is JSON"))
        .collect();
    let urls: Vec<&str> = sent.iter().map(|one| one.url.as_str()).collect();
    assert_eq!(
        (got, urls, bodies[0]["model"].clone()),
        (
            Ok(json!({"ready": true})),
            vec!["http://127.0.0.1:11434/v1/chat/completions"],
            json!("qwen3:8b")
        )
    );
}

/// A provider that needs a key gets no request without one, and the person is
/// told the file and the name (`DOOR-key`, `PROG-env-file`).
#[rstest]
#[case::not_set(&[])]
#[case::empty(&[("OPENROUTER_API_KEY", "")])]
#[tokio::test]
async fn with_no_key_nothing_is_asked_and_the_door_says_so(
    #[case] env: &'static [(&'static str, &'static str)],
) {
    let (door, wire) = shipped(env);

    let got = door.job(job()).await;

    assert_eq!(
        got,
        Err(Refusal::NoKey(String::from(
            "no key for openrouter: write the line OPENROUTER_API_KEY=your-key in \
             /the data/env, and start Thread Flow again"
        )))
    );
    assert!(wire.sent.lock().expect("the lock").is_empty());
}

#[tokio::test]
async fn a_provider_the_registry_does_not_hold_is_refused_by_name() {
    let (door, _wire) = shipped(&[]);
    let mut asked = turn();
    asked.model.profile = String::from("nowhere");

    let got = door.turn(asked, &Stop::new()).await;

    assert_eq!(
        got,
        Err(Refusal::Refused(String::from(
            "the provider nowhere is missing or disabled"
        )))
    );
}

/// The door waits what the provider asks for, and no less (`DOOR-retry`).
#[tokio::test(start_paused = true)]
async fn the_door_asks_again_after_the_wait_the_provider_names() {
    let (door, host) = door(vec![Err(wait(Some(7))), Ok(said(r#"{"ready":true}"#))]);
    let began = tokio::time::Instant::now();

    let got = door.job(job()).await;

    assert_eq!(got, Ok(json!({"ready": true})));
    assert_eq!((host.calls().len(), began.elapsed().as_secs()), (2, 7));
}

#[tokio::test(start_paused = true)]
async fn with_no_wait_named_the_door_waits_longer_each_time_and_stops_at_three_tries() {
    let (door, host) = door(vec![Err(wait(None)), Err(wait(None)), Err(wait(None))]);
    let began = tokio::time::Instant::now();

    let got = door.job(job()).await;

    assert_eq!(
        got,
        Err(Refusal::Busy {
            why: String::from("slow down"),
            until: now() + Duration::from_secs(60),
        })
    );
    assert_eq!((host.calls().len(), began.elapsed().as_secs()), (3, 3));
}

/// A wait longer than the job has is the caller's to keep: it is told when to
/// come back (`DOOR-refusal`).
#[tokio::test(start_paused = true)]
async fn a_wait_past_the_jobs_time_is_given_back_at_once_with_its_end() {
    let (door, host) = door(vec![Err(wait(Some(3600)))]);
    let began = tokio::time::Instant::now();

    let got = door.job(job()).await;

    assert_eq!(
        got,
        Err(Refusal::Busy {
            why: String::from("slow down"),
            until: now() + Duration::from_secs(3600),
        })
    );
    assert_eq!((host.calls().len(), began.elapsed().as_secs()), (1, 0));
}

/// Once a run is stopped, nothing more is asked for it (`DOOR-turn`).
#[tokio::test(start_paused = true)]
async fn a_stopped_run_is_not_tried_again() {
    let (door, host) = door(vec![Err(wait(None)), Ok(said("late"))]);
    let stop = Stop::new();
    stop.stop();

    let got = door.turn(turn(), &stop).await;

    assert!(matches!(got, Err(Refusal::Busy { .. })), "{got:?}");
    assert_eq!(host.calls().len(), 1);
}

/// A host that never answers.
struct Silent;

impl thread_flow_inference::Providers for Silent {
    fn call(
        &self,
        _call: Call,
        _stop: Stop,
    ) -> futures::future::BoxFuture<'_, Result<Turn, Failed>> {
        Box::pin(std::future::pending())
    }
}

#[tokio::test(start_paused = true)]
async fn a_provider_that_never_answers_is_given_up_after_the_jobs_time() {
    let door = replay::door(Arc::new(Silent));
    let began = tokio::time::Instant::now();

    let got = door.job(job()).await;

    assert!(matches!(got, Err(Refusal::Busy { .. })), "{got:?}");
    assert_eq!(began.elapsed().as_secs(), 60);
}

/// What the provider says no to is not asked again (`DOOR-retry`).
#[rstest]
#[case::quota(
    Failed::Quota(String::from("no")),
    Refusal::Refused(String::from("no"))
)]
#[case::refused(
    Failed::Refused(String::from("no")),
    Refusal::Refused(String::from("no"))
)]
#[case::key(Failed::Fatal(String::from("no")), Refusal::NoKey(String::from("no")))]
#[case::context(
    Failed::ContextTooLarge(String::from("no")),
    Refusal::TooLarge(String::from("no"))
)]
#[case::empty(
    Failed::Empty(String::from("no")),
    Refusal::WrongShape(String::from("no"))
)]
#[tokio::test]
async fn a_refusal_is_named_and_not_tried_again(#[case] failed: Failed, #[case] want: Refusal) {
    let (door, host) = door(vec![Err(failed)]);

    let got = door.job(job()).await;

    assert_eq!((got, host.calls().len()), (Err(want), 1));
}

/// The door knows shapes, and its words never quote the answer
/// (`DOOR-shape`).
#[rstest]
#[case::words("It is ready.", "the model's answer is not JSON")]
#[case::another_type(
    r#"{"ready":"secret"}"#,
    "the model's answer does not fit the shape at \"/ready\""
)]
#[case::another_key(
    r#"{"ready":true,"secret":1}"#,
    "the model's answer does not fit the shape at \"\""
)]
#[tokio::test]
async fn an_answer_in_another_shape_is_refused_and_not_quoted(
    #[case] answer: &str,
    #[case] why: &str,
) {
    let (door, _host) = door(vec![Ok(said(answer))]);

    let got = door.job(job()).await;

    assert_eq!(got, Err(Refusal::WrongShape(why.to_owned())));
}

/// A request over its cap is never sent: it is refused as it is made
/// (`DOOR-caps`).
#[rstest]
#[case::input(schema(), 30, 50, "too large")]
#[case::cap_in(schema(), 16_001, 50, "refused")]
#[case::cap_out(schema(), 200, 4_001, "refused")]
#[case::no_answer(schema(), 200, 0, "refused")]
#[case::no_schema(json!({"type": "nonsense"}), 200, 50, "refused")]
fn a_job_over_a_cap_or_with_no_schema_is_not_made(
    #[case] schema: Value,
    #[case] most_in: u32,
    #[case] most_out: u32,
    #[case] kind: &str,
) {
    let made = Job::new(
        &character("openrouter", "deepseek/deepseek-v4-flash"),
        "Say whether the card is ready.",
        "It is.",
        schema,
        most_in,
        most_out,
    );

    let got = match made {
        Err(Refusal::TooLarge(_)) => "too large",
        Err(Refusal::Refused(_)) => "refused",
        _ => "made",
    };
    assert_eq!(got, kind);
}

/// A model on the device is loaded by the smallest call its provider takes:
/// one word in, one token back, no tools, to the model the run will use
/// (`DOOR-warm`).
#[tokio::test]
async fn a_warm_up_is_one_word_in_and_one_token_back() {
    let (door, host) = door(vec![Ok(said(""))]);
    let model = thread_flow_ports::host::Model {
        provider: String::from("ollama"),
        model: String::from("gpt-oss:20b"),
    };

    let got = door.warm(&model).await;

    let asked = host.calls().remove(0);
    assert_eq!(
        (
            got,
            asked.model.profile.as_str(),
            asked.model.model.as_str(),
            asked.messages.len(),
            asked.tools.len(),
            asked.sampling.max_tokens,
        ),
        (Ok(()), "ollama", "gpt-oss:20b", 1, 0, Some(1))
    );
}

/// A model that answers a warm-up with no text, as a reasoning model does
/// when it reasons through its one token, is loaded (`DOOR-warm`).
#[tokio::test]
async fn a_warm_up_answered_with_no_text_has_loaded_the_model() {
    let (door, _host) = door(vec![Err(Failed::Empty(String::from("no text")))]);
    let model = thread_flow_ports::host::Model {
        provider: String::from("ollama"),
        model: String::from("gpt-oss:20b"),
    };

    let got = door.warm(&model).await;

    assert_eq!(got, Ok(()));
}

/// A warm-up the provider refuses is a refusal for the log, and nothing more
/// (`DOOR-warm`).
#[tokio::test]
async fn a_warm_up_the_provider_refuses_says_why() {
    let (door, _host) = door(vec![Err(Failed::Refused(String::from("no such model")))]);
    let model = thread_flow_ports::host::Model {
        provider: String::from("ollama"),
        model: String::from("gone"),
    };

    let got = door.warm(&model).await;

    assert_eq!(got, Err(Refusal::Refused(String::from("no such model"))));
}

/// A run's turn may hear the answer's words as the provider writes them, and
/// still gets the whole turn (`DOOR-stream`).
#[tokio::test]
async fn a_turn_hears_the_words_as_they_come_and_gets_the_whole_turn() {
    let wire = Arc::new(thread_flow_inference::Recorded::answering(
        200,
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\" there\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
    ));
    let mut streaming =
        thread_flow_inference::Profile::from_json(thread_flow_inference::profiles::OLLAMA)
            .expect("the ollama profile");
    streaming.name = String::from("openrouter");
    let host: Arc<dyn thread_flow_inference::Providers> =
        Arc::new(thread_flow_inference::Adapters::new(
            wire,
            vec![streaming],
            std::collections::BTreeMap::new(),
        ));
    let door = ModelDoor::new(Arc::new(move |_| Ok(Arc::clone(&host))), Arc::new(now));
    let pieces = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&pieces);

    let got = door
        .turn_heard(
            turn(),
            &Stop::new(),
            Arc::new(move |piece: &str| heard.lock().expect("the lock").push(piece.to_owned())),
        )
        .await
        .expect("a turn");

    assert_eq!(
        (
            got.text.as_deref(),
            pieces.lock().expect("the lock").clone()
        ),
        (
            Some("Hi there"),
            vec![String::from("Hi"), String::from(" there")]
        )
    );
}

/// What `/api/show` says `gpt-oss:20b` was built to read.
const SHOWN: &str = r#"{"model_info":{"gptoss.context_length":131072}}"#;

#[rstest]
#[case::one(r#"{"model_info":{"llama.context_length":8192}}"#, Some(8_192))]
#[case::largest(
    r#"{"model_info":{"llama.context_length":8192,"general.context_length":131072}}"#,
    Some(131_072)
)]
#[case::none(r#"{"model_info":{}}"#, None)]
#[case::no_info(r#"{"details":{"family":"llama"}}"#, None)]
#[case::not_json("not json", None)]
/// The context Ollama's `/api/show` says a model was built to read is the
/// largest number any `<architecture>.context_length` key names, and nothing
/// is guessed (`DOOR-reads`).
fn ollama_show_names_the_context_a_model_was_built_to_read(
    #[case] body: &str,
    #[case] want: Option<u64>,
) {
    assert_eq!(ollama_declared(body), want);
}

/// A host on the loopback address that answers one request as Ollama's
/// `/api/show` does, and gives back the request's first line.
fn ollama_show() -> (u16, std::thread::JoinHandle<String>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut asked = [0_u8; 4096];
        let read = std::io::Read::read(&mut stream, &mut asked).expect("the request");
        let answer = format!(
            "HTTP/1.1 200 OK\ncontent-length: {}\nconnection: close\n\n{SHOWN}",
            SHOWN.len()
        );
        std::io::Write::write_all(&mut stream, answer.as_bytes()).expect("the answer");
        String::from_utf8_lossy(&asked[..read])
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned()
    });
    (port, served)
}

/// The built-in Ollama profile's model's own context is read from the host it
/// names, beside its OpenAI-compatible address (`DOOR-reads`).
#[tokio::test]
async fn the_ollama_profile_reads_the_context_its_model_was_built_to_read() {
    let (port, served) = ollama_show();
    let held = registry::load(&MemoryStore::new()).expect("the shipped profiles");
    let reads = declared_context(
        Arc::new(Mutex::new(held)),
        reqwest::Client::new(),
        Arc::new(move |name| {
            (name == "OLLAMA_HOST").then(|| format!("http://127.0.0.1:{port}/v1"))
        }),
    );

    let read = reads("ollama", "gpt-oss:20b").await;

    let asked = served.join().expect("the host answered");
    assert_eq!(
        (read, asked.as_str()),
        (Some(131_072), "POST /api/show HTTP/1.1")
    );
}

/// A model its provider runs with less context than a run needs is named with
/// the model, the context read, and what to set (`DOOR-context`).
#[test]
fn too_small_names_the_model_the_context_and_what_to_set() {
    let model = character("ollama", "gpt-oss:20b");

    let said = too_small(&model, 4_096, 12_000, Some(131_072));

    assert!(said.contains("ollama/gpt-oss:20b"), "{said}");
    assert!(said.contains("4096"), "{said}");
    assert!(said.contains("12000"), "{said}");
    assert!(said.contains("OLLAMA_CONTEXT_LENGTH"), "{said}");
}

/// A model that itself reads too little is named with what to do instead, not
/// a context to set (`DOOR-context`).
#[test]
fn too_small_for_a_model_that_itself_reads_too_little_says_to_choose_another() {
    let model = character("ollama", "gpt-oss:20b");

    let said = too_small(&model, 4_096, 12_000, Some(8_192));

    assert!(said.contains("reads 8192 tokens"), "{said}");
    assert!(said.contains("reads more"), "{said}");
    assert!(!said.contains("OLLAMA_CONTEXT_LENGTH"), "{said}");
}
