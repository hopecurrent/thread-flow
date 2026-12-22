// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(dead_code)]
//! Test support: a recorded provider run, so a test drives rig's real wire
//! with no key and no cost. One reply is recorded for each scripted step,
//! as OpenRouter's OpenAI-compatible JSON.

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use thread_flow_inference::{Adapters, Profile, Providers, Quirks};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::Model;
use thread_flow_server::inner::fake::Step;
use thread_flow_server::inner::ours::Ours;
use thread_flow_server::model_door::{ModelDoor, Reads};
use thread_flow_server::registry::{self, Env};
use thread_flow_service::resources::Registry;

/// The provider and model a replayed run names.
#[must_use]
pub fn model() -> Model {
    Model {
        provider: String::from("openrouter"),
        model: String::from("openai/gpt-4o-mini"),
    }
}

/// The recorded reply for one turn of `step`, as OpenRouter's
/// OpenAI-compatible JSON.
#[must_use]
pub fn reply(index: usize, step: &Step) -> String {
    let message = match step {
        Step::Text { text } => json!({ "role": "assistant", "content": text }),
        Step::Tool { name, args } => json!({
            "role": "assistant",
            "content": Value::Null,
            "tool_calls": [{
                "id": format!("call-{index}"),
                "type": "function",
                "function": { "name": name, "arguments": args.to_string() },
            }],
        }),
    };
    let finish = match step {
        Step::Text { .. } => "stop",
        Step::Tool { .. } => "tool_calls",
    };
    json!({
        "id": format!("chatcmpl-{index}"),
        "object": "chat.completion",
        "created": 1,
        "model": "replay",
        "choices": [{ "index": 0, "message": message, "finish_reason": finish }],
        "provider": PROVIDER,
        "service_tier": TIER,
        "usage": {
            "prompt_tokens": 120,
            "completion_tokens": 30,
            "total_tokens": 150,
            "cost": BILLED_USD,
            "prompt_tokens_details": { "cached_tokens": 100 },
            "completion_tokens_details": { "reasoning_tokens": 10 },
        },
    })
    .to_string()
}

/// The serving provider each recorded reply names.
pub const PROVIDER: &str = "DeepSeek";

/// The service tier each recorded reply names.
pub const TIER: &str = "standard";

/// What OpenRouter billed for each recorded reply, in dollars.
pub const BILLED_USD: f64 = 0.000_042;

/// `reply` as a provider that names no bill, no serving provider, and no
/// tier would send it.
#[must_use]
pub fn unbilled_reply(index: usize, step: &Step) -> String {
    let mut reply: Value = serde_json::from_str(&reply(index, step)).expect("the reply is JSON");
    let object = reply.as_object_mut().expect("the reply is an object");
    object.remove("provider");
    object.remove("service_tier");
    if let Some(usage) = object.get_mut("usage").and_then(Value::as_object_mut) {
        usage.remove("cost");
    }
    reply.to_string()
}

/// A loop over the recorded replies [`reply`] makes, one for each step,
/// through the provider wire.
#[must_use]
pub fn loop_for(steps: &[Step]) -> Ours {
    ours_of(steps, reply)
}

/// A loop over the recorded replies [`unbilled_reply`] makes, which say no
/// cost.
#[must_use]
pub fn loop_unbilled(steps: &[Step]) -> Ours {
    ours_of(steps, unbilled_reply)
}

/// A tool step.
#[must_use]
pub fn tool(name: &str, args: Value) -> Step {
    Step::Tool {
        name: name.to_owned(),
        args,
    }
}

/// A text step.
#[must_use]
pub fn text(text: &str) -> Step {
    Step::Text {
        text: text.to_owned(),
    }
}

/// A transport that answers each request with the next recorded body, and
/// keeps what it was asked. It reaches no network.
#[derive(Debug, Default)]
pub struct Replied {
    bodies: Mutex<Vec<String>>,
    sent: Mutex<Vec<thread_flow_inference::Request>>,
}

impl Replied {
    /// The messages of each request it was sent, as the wire wrote them.
    pub fn messages(&self) -> Vec<Value> {
        let sent = self.sent.lock().expect("the lock");
        sent.iter()
            .map(|asked| serde_json::from_str::<Value>(&asked.body).expect("a request is JSON"))
            .map(|body| body["messages"].clone())
            .collect()
    }
}

impl Replied {
    /// The names of the tools each request it was sent offered, in order.
    #[allow(
        dead_code,
        reason = "not every test that shares this module reads the tools"
    )]
    pub fn tools(&self) -> Vec<Vec<String>> {
        let sent = self.sent.lock().expect("the lock");
        sent.iter()
            .map(|asked| serde_json::from_str::<Value>(&asked.body).expect("a request is JSON"))
            .map(|body| {
                body["tools"]
                    .as_array()
                    .map(|tools| {
                        tools
                            .iter()
                            .filter_map(|tool| tool["function"]["name"].as_str())
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect()
    }
}

impl thread_flow_inference::Wire for Replied {
    fn post(
        &self,
        asked: thread_flow_inference::Request,
    ) -> futures::future::BoxFuture<'_, Result<thread_flow_inference::Reply, String>> {
        self.sent.lock().expect("the lock").push(asked);
        let body = {
            let mut bodies = self.bodies.lock().expect("the lock");
            if bodies.is_empty() {
                return Box::pin(async { Err(String::from("the recording ran out")) });
            }
            bodies.remove(0)
        };
        Box::pin(async move {
            Ok(thread_flow_inference::Reply {
                status: 200,
                headers: Vec::new(),
                body,
            })
        })
    }
}

/// The door to one host, whatever provider a call names.
#[must_use]
pub fn door(host: Arc<dyn Providers>) -> ModelDoor {
    ModelDoor::new(
        Arc::new(move |_| Ok(Arc::clone(&host))),
        Arc::new(SystemTime::now),
    )
}

/// A loop of thread-flow's own over a recorded wire, one reply for each step.
#[must_use]
pub fn ours_of(steps: &[Step], reply: fn(usize, &Step) -> String) -> Ours {
    ours_and_wire(steps, reply).0
}

/// The same loop, with the wire that keeps what it was sent.
#[must_use]
pub fn ours_and_wire(steps: &[Step], reply: fn(usize, &Step) -> String) -> (Ours, Arc<Replied>) {
    let bodies = steps
        .iter()
        .enumerate()
        .map(|(index, step)| reply(index, step))
        .collect();
    let profile = Profile {
        name: String::from("openrouter"),
        base_url: String::from("https://openrouter.ai/api/v1"),
        api: thread_flow_inference::Api::ChatCompletions,
        models: Vec::new(),
        key_env: Vec::new(),
        base_env: Vec::new(),
        // The recorded replies are whole answers, not streams.
        quirks: Quirks {
            streams: false,
            temperature: true,
            json_schema: true,
            preferences: true,
            ..Quirks::default()
        },
        keep_alive: None,
        context_from: None,
    };
    let wire = Arc::new(Replied {
        bodies: Mutex::new(bodies),
        sent: Mutex::new(Vec::new()),
    });
    let adapters = Adapters::new(
        Arc::clone(&wire) as Arc<dyn thread_flow_inference::Wire>,
        vec![profile],
        std::collections::BTreeMap::from([(
            String::from("openrouter"),
            String::from("a-replay-key"),
        )]),
    );
    (Ours::new(door(Arc::new(adapters))), wire)
}

/// A loop of thread-flow's own over the recorded replies of `steps`.
#[must_use]
pub fn ours_for(steps: &[Step]) -> Ours {
    ours_of(steps, reply)
}

/// A host on the loopback address that answers one request with `body` as
/// Ollama does, and gives back the request's first line.
#[must_use]
pub fn ollama_host(body: &'static str) -> (u16, std::thread::JoinHandle<String>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut asked = [0_u8; 4096];
        let read = std::io::Read::read(&mut stream, &mut asked).expect("the request");
        let answer = format!(
            "HTTP/1.1 200 OK\ncontent-length: {}\nconnection: close\n\n{body}",
            body.len()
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

/// Reads the context a host on the loopback address says, over the door's
/// `reads` built by `build`, and gives back what it read and the first line
/// the host was asked.
pub async fn reads_over_host(
    build: impl FnOnce(Arc<Mutex<Registry>>, reqwest::Client, Env) -> Reads,
    body: &'static str,
) -> (Option<u64>, String) {
    let (port, served) = ollama_host(body);
    let held = registry::load(&MemoryStore::new()).expect("the shipped profiles");
    let reads = build(
        Arc::new(Mutex::new(held)),
        reqwest::Client::new(),
        Arc::new(move |name| {
            (name == "OLLAMA_HOST").then(|| format!("http://127.0.0.1:{port}/v1"))
        }),
    );
    let read = reads("ollama", "gpt-oss:20b").await;
    let asked = served.join().expect("the host answered");
    (read, asked)
}
