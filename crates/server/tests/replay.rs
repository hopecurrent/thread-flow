// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A recorded run replayed in place of the network: a test drives rig's real
//! provider wire with no key and no cost, over the exchanges `common/replay`
//! records from a script. One definition of the reply JSON serves every test.

#[path = "common/replay.rs"]
mod replay;

use futures::future::BoxFuture;
use replay::{text, tool};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use thread_flow_domain::usage::{MicroUsd, ModelUse, Priced, Usage};
use thread_flow_ports::host::{Ending, HostError, Outcome, Question, Tool};
use thread_flow_server::inner::fake::Step;
use thread_flow_server::inner::{Edges, Loop, LoopRequest, Ran, Stop};

/// Edges that answer the core's questions for a card with no file yet, and
/// record what the loop asked.
struct Recording {
    order: Mutex<Vec<String>>,
    asked: Mutex<Vec<String>>,
    used: Mutex<Vec<ModelUse>>,
}

impl Recording {
    fn new() -> Recording {
        Recording {
            order: Mutex::new(Vec::new()),
            asked: Mutex::new(Vec::new()),
            used: Mutex::new(Vec::new()),
        }
    }

    fn saw(&self, what: &str) {
        self.order.lock().expect("the lock").push(what.to_owned());
    }
}

impl Edges for Recording {
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>> {
        self.saw("context");
        Box::pin(async move { Ok(messages) })
    }

    fn permit(&self, tool: &str, _args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        self.saw(&format!("permit {tool}"));
        Box::pin(async move { Ok(None) })
    }

    fn ask(&self, question: Question) -> BoxFuture<'_, Result<Outcome, String>> {
        self.saw("ask");
        self.asked
            .lock()
            .expect("the lock")
            .push(format!("{question:?}"));
        Box::pin(async move {
            match question {
                // The card's file does not exist yet, so a write may make it.
                Question::ReadFile { .. } => Ok(Outcome::Failed {
                    error: HostError::NotFound,
                    text: String::from("no such file"),
                }),
                _ => Ok(Outcome::Done),
            }
        })
    }

    fn entry(&self, _entry: Value) -> Result<(), String> {
        Ok(())
    }

    fn used(&self, used: ModelUse) -> Result<(), String> {
        self.used.lock().expect("the lock").push(used);
        Ok(())
    }
}

/// One run of `two_steps` through `inner`, with a write the core allows,
/// and the edges it asked.
async fn ran_steps(inner: &dyn Loop) -> (Ran, Arc<Recording>) {
    let edges = Arc::new(Recording::new());
    let request = LoopRequest {
        run: String::from("card-0"),
        cwd: PathBuf::from("/work"),
        system: String::from("You are a test."),
        prompt: String::from("write a note"),
        model: replay::model(),
        tools: vec![Tool::Write],
        entries: Vec::new(),
    };
    let ran = inner
        .run(request, Arc::clone(&edges) as Arc<dyn Edges>, Stop::new())
        .await;
    (ran, edges)
}

/// The uses the core was told in one run through `inner`, in order.
async fn uses_of(inner: &dyn Loop) -> Vec<ModelUse> {
    let (_, edges) = ran_steps(inner).await;
    edges.used.lock().expect("the lock").clone()
}

fn two_steps() -> Vec<Step> {
    vec![
        tool("write", json!({ "path": "note.md", "content": "hi" })),
        text("done"),
    ]
}

/// The use one recorded reply gives, priced as `priced` says.
fn one_use(priced: Priced, served_by: Option<&str>, tier: Option<&str>) -> ModelUse {
    ModelUse {
        model: String::from("openrouter/openai/gpt-4o-mini"),
        served_by: served_by.map(str::to_owned),
        tier: tier.map(str::to_owned),
        usage: Usage {
            input_tokens: 120,
            output_tokens: 30,
            cached_input_tokens: 100,
            reasoning_tokens: 10,
            ..Usage::one(priced)
        },
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_answered_request_tells_the_core_its_tokens_its_bill_and_who_served_it() {
    let billed = MicroUsd::from_usd(replay::BILLED_USD).expect("a price");
    let expected = one_use(
        Priced::Billed(billed),
        Some(replay::PROVIDER),
        Some(replay::TIER),
    );

    let used = uses_of(&replay::loop_for(&two_steps())).await;

    let counts: Vec<(String, Option<&str>, u64)> = used
        .iter()
        .map(|used| {
            (
                used.model.clone(),
                used.served_by.as_deref(),
                used.usage.cost.micros(),
            )
        })
        .collect();
    assert_eq!(
        counts,
        vec![
            (
                expected.model.clone(),
                Some(replay::PROVIDER),
                expected.usage.cost.micros()
            );
            2
        ]
    );
    assert_eq!(
        used.iter()
            .map(|used| used.usage.requests)
            .collect::<Vec<_>>(),
        vec![1, 1]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_with_no_bill_is_kept_as_an_unknown_cost() {
    let used = uses_of(&replay::loop_unbilled(&two_steps())).await;

    let unknown = used
        .first()
        .map(|used| (used.usage.estimated, used.usage.unpriced));
    assert!(
        matches!(unknown, Some((estimate, 1)) if estimate == MicroUsd::ZERO),
        "{used:?}"
    );
    assert_eq!(used.first().and_then(|used| used.served_by.clone()), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_recorded_openrouter_run_replays_through_the_real_wire_and_the_core_answers_the_write() {
    let steps = two_steps();
    let inner = replay::loop_for(&steps);

    let (ran, edges) = ran_steps(&inner).await;

    assert_eq!(
        ran.ending,
        Ending::Done {
            text: String::from("done"),
        },
        "{ran:?}"
    );
    let order = edges.order.lock().expect("the lock").clone();
    assert_eq!(
        order.first().map(String::as_str),
        Some("context"),
        "{order:?}"
    );
    assert!(
        order.contains(&String::from("permit write")),
        "the recorded tool call went through the core: {order:?}"
    );
    let asked = edges.asked.lock().expect("the lock").join("\n");
    assert!(
        asked.contains("WriteFile") && asked.contains("note.md"),
        "the write reached the core: {asked}"
    );
}
