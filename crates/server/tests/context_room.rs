// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The room a run's model has: what a host on the device says its model reads
//! as it runs (`DOOR-reads`), and the room the loop tells the core with each
//! context question, so the core cuts the context to fit (`RUN-context`).

#[path = "common/replay.rs"]
mod replay;

use futures::future::BoxFuture;
use replay::text;
use rstest::rstest;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use thread_flow_domain::usage::ModelUse;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Outcome, Question, Tool};
use thread_flow_server::inner::ours::Ours;
use thread_flow_server::inner::scripted::Scripted;
use thread_flow_server::inner::{Edges, Granted, Loop, LoopRequest, Stop};
use thread_flow_server::model_door::{loaded_context, ollama_loaded};
use thread_flow_server::registry;

/// What `/api/ps` says while `gpt-oss:20b` is loaded with a 16k context.
const LOADED: &str = r#"{"models":[{"name":"gpt-oss:20b","model":"gpt-oss:20b","size_vram":12748796722,"context_length":16384}]}"#;

/// Edges that allow everything and keep the room each context question
/// carried.
#[derive(Default)]
struct Rooms {
    rooms: Mutex<Vec<Option<u64>>>,
}

impl Rooms {
    fn rooms(&self) -> Vec<Option<u64>> {
        self.rooms.lock().expect("the lock").clone()
    }
}

impl Edges for Rooms {
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>> {
        Box::pin(async move { Ok(messages) })
    }

    fn request(
        &self,
        messages: Vec<Value>,
        room: Option<u64>,
    ) -> BoxFuture<'_, Result<Granted, String>> {
        self.rooms.lock().expect("the lock").push(room);
        Box::pin(async move { Ok(Granted::context(messages)) })
    }

    fn permit(&self, _tool: &str, _args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async { Ok(None) })
    }

    fn ask(&self, _question: Question) -> BoxFuture<'_, Result<Outcome, String>> {
        Box::pin(async { Ok(Outcome::Done) })
    }

    fn entry(&self, _entry: Value) -> Result<(), String> {
        Ok(())
    }

    fn used(&self, _used: ModelUse) -> Result<(), String> {
        Ok(())
    }
}

/// One run's request: short instructions, one tool.
fn request() -> LoopRequest {
    LoopRequest {
        run: String::from("card-0"),
        cwd: PathBuf::from("/work"),
        system: String::from("You are a test."),
        prompt: String::from("hi"),
        model: replay::model(),
        tools: vec![Tool::Read],
        entries: Vec::new(),
    }
}

/// The rooms one run of one text answer told the core, over a door whose
/// host says its model reads `reads`.
async fn rooms_told(reads: Option<u64>) -> Vec<Option<u64>> {
    let door = replay::door(Arc::new(Scripted::new(vec![text("done")])))
        .reading(Arc::new(move |_, _| Box::pin(async move { reads })));
    let edges = Arc::new(Rooms::default());
    Ours::new(door)
        .run(request(), Arc::clone(&edges) as _, Stop::new())
        .await;
    edges.rooms()
}

/// The core is told the tokens the model reads less what goes with every
/// request, the instructions and the tools (`RUN-context`).
#[tokio::test]
async fn each_request_tells_the_core_the_room_beside_the_instructions_and_tools() {
    let rooms = rooms_told(Some(16_384)).await;

    assert_eq!(rooms.len(), 1);
    let room = rooms[0].expect("a room");
    assert!((16_000..16_384).contains(&room), "the room was {room}");
}

/// A host that says nothing of its model leaves the room unstated, and the
/// core's own budget stands (`DOOR-reads`).
#[tokio::test]
async fn a_host_that_says_nothing_states_no_room() {
    let rooms = rooms_told(None).await;

    assert_eq!(rooms, vec![None]);
}

#[rstest]
#[case::loaded(LOADED, "gpt-oss:20b", Some(16_384))]
#[case::another_loaded(LOADED, "qwen3:8b", None)]
#[case::none_loaded(r#"{"models":[]}"#, "gpt-oss:20b", None)]
#[case::not_json("not json", "gpt-oss:20b", None)]
/// The context Ollama runs a loaded model with is the one `/api/ps` names for
/// it; a model it does not name reads none, and nothing is guessed
/// (`DOOR-reads`).
fn ollama_names_the_context_of_a_loaded_model(
    #[case] body: &str,
    #[case] model: &str,
    #[case] want: Option<u64>,
) {
    assert_eq!(ollama_loaded(body, model), want);
}

/// A host on the loopback address that answers one request as Ollama's
/// `/api/ps` does with `gpt-oss:20b` loaded, and gives back the request's
/// first line.
fn ollama_ps() -> (u16, std::thread::JoinHandle<String>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut asked = [0_u8; 4096];
        let read = std::io::Read::read(&mut stream, &mut asked).expect("the request");
        let answer = format!(
            "HTTP/1.1 200 OK
content-length: {}
connection: close

{LOADED}",
            LOADED.len()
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

/// The built-in Ollama profile's context is read from the host it names,
/// beside its OpenAI-compatible address (`DOOR-reads`).
#[tokio::test]
async fn the_ollama_profile_reads_the_context_its_host_runs_the_model_with() {
    let (port, served) = ollama_ps();
    let held = registry::load(&MemoryStore::new()).expect("the shipped profiles");
    let reads = loaded_context(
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
        (Some(16_384), "GET /api/ps HTTP/1.1")
    );
}

/// A provider whose profile says nothing of its context is not asked
/// (`DOOR-reads`).
#[tokio::test]
async fn a_hosted_profile_is_not_asked_what_its_model_reads() {
    let held = registry::load(&MemoryStore::new()).expect("the shipped profiles");
    let reads = loaded_context(
        Arc::new(Mutex::new(held)),
        reqwest::Client::new(),
        Arc::new(|_| None),
    );

    let read = reads("openrouter", "any/model").await;

    assert_eq!(read, None);
}
