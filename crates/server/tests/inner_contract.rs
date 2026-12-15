// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The contract of the inner loop's port (`src/inner.rs`), held for
//! thread-flow's own loop and for the fake alike (the spec's
//! `test-contract-suite-every-implementation`): each test names the line of
//! the contract it holds, and takes the implementation as a case, so no test
//! holds a loop or a branch. Ported from the model host's TypeScript suite of
//! Nov 22, 2026. No test reaches the network: a test scripts a run's turns,
//! and replays them through the recorded wire and through the fake alike.

#[path = "common/replay.rs"]
mod replay;

use futures::future::BoxFuture;
use replay::{text, tool};
use rstest::rstest;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use thread_flow_domain::usage::ModelUse;
use thread_flow_ports::host::{Ending, Model, Outcome, Question, Tool};
use thread_flow_server::inner::fake::{FakeLoop, Step};
use thread_flow_server::inner::ours::Ours;
use thread_flow_server::inner::scripted::Scripted;
use thread_flow_server::inner::{Edges, Loop, LoopRequest, Stop};

/// The turns most tests script: ask a tool, then answer.
fn steps() -> Vec<Step> {
    vec![
        tool("tell", json!({ "to": "ana", "text": "hello" })),
        text("done"),
    ]
}

/// One run's request, over a provider's model a test replays.
fn request() -> LoopRequest {
    LoopRequest {
        run: String::from("card-0"),
        cwd: PathBuf::from("/work"),
        system: String::from("You are a test."),
        prompt: String::from("hi"),
        model: replay::model(),
        tools: vec![Tool::Tell],
        entries: Vec::new(),
    }
}

/// One implementation of the port, by the name its cases use.
fn inner(name: &str, steps: &[Step]) -> Arc<dyn Loop> {
    match name {
        "the fake" => Arc::new(FakeLoop::new(steps.to_vec())),
        "ours" => Arc::new(Ours::new(replay::door(Arc::new(Scripted::new(
            steps.to_vec(),
        ))))),
        other => panic!("no inner loop named {other}"),
    }
}

/// Edges that fail one way, by the name the cases use.
fn broken(which: &str) -> Recording {
    match which {
        "context" => Recording {
            context: Mode::Fails,
            ..Recording::new()
        },
        "permit" => Recording {
            permit: Mode::Fails,
            ..Recording::new()
        },
        "ask" => Recording {
            ask: Mode::Fails,
            ..Recording::new()
        },
        "entry" => Recording {
            entry: Mode::Fails,
            ..Recording::new()
        },
        other => panic!("no edge named {other}"),
    }
}

/// How an edge behaves.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Fine,
    Fails,
}

/// Edges that allow everything unless told otherwise, and record what the
/// loop asked, in order.
struct Recording {
    order: Mutex<Vec<String>>,
    entries: Mutex<Vec<Value>>,
    contexts: Mutex<usize>,
    context: Mode,
    permit: Mode,
    ask: Mode,
    entry: Mode,
    refuse: Option<String>,
    stop_at_permit: Mutex<Option<Stop>>,
}

impl Recording {
    fn new() -> Recording {
        Recording {
            order: Mutex::new(Vec::new()),
            entries: Mutex::new(Vec::new()),
            contexts: Mutex::new(0),
            context: Mode::Fine,
            permit: Mode::Fine,
            ask: Mode::Fine,
            entry: Mode::Fine,
            refuse: None,
            stop_at_permit: Mutex::new(None),
        }
    }

    fn saw(&self, what: &str) {
        self.order.lock().expect("the lock").push(what.to_owned());
    }

    fn order(&self) -> Vec<String> {
        self.order.lock().expect("the lock").clone()
    }

    fn at(&self, what: &str) -> Option<usize> {
        self.order().iter().position(|seen| seen == what)
    }

    fn entries(&self) -> Vec<Value> {
        self.entries.lock().expect("the lock").clone()
    }

    fn contexts(&self) -> usize {
        *self.contexts.lock().expect("the lock")
    }
}

impl Edges for Recording {
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>> {
        *self.contexts.lock().expect("the lock") += 1;
        self.saw("context");
        let mode = self.context;
        Box::pin(async move {
            match mode {
                Mode::Fine => Ok(messages),
                Mode::Fails => Err(String::from("no context today")),
            }
        })
    }

    fn permit(&self, tool: &str, _args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        self.saw(&format!("permit {tool}"));
        if let Some(stop) = self.stop_at_permit.lock().expect("the lock").as_ref() {
            stop.stop();
        }
        let (mode, refuse) = (self.permit, self.refuse.clone());
        Box::pin(async move {
            match mode {
                Mode::Fine => Ok(refuse),
                Mode::Fails => Err(String::from("the device said no")),
            }
        })
    }

    fn ask(&self, question: Question) -> BoxFuture<'_, Result<Outcome, String>> {
        let kind = match question {
            Question::Tell { .. } => "tell",
            _ => "other",
        };
        self.saw(&format!("ask {kind}"));
        let mode = self.ask;
        Box::pin(async move {
            match mode {
                Mode::Fine => Ok(Outcome::Done),
                Mode::Fails => Err(String::from("the device said no")),
            }
        })
    }

    fn entry(&self, entry: Value) -> Result<(), String> {
        self.saw("entry");
        if self.entry == Mode::Fails {
            return Err(String::from("the entry was refused"));
        }
        self.entries.lock().expect("the lock").push(entry);
        Ok(())
    }

    fn used(&self, _used: ModelUse) -> Result<(), String> {
        Ok(())
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
}

fn run_with(inner: &Arc<dyn Loop>, request: LoopRequest, edges: &Arc<Recording>) -> Ending {
    run_stopped(inner, request, edges, &Stop::new())
}

fn run_stopped(
    inner: &Arc<dyn Loop>,
    request: LoopRequest,
    edges: &Arc<Recording>,
    stop: &Stop,
) -> Ending {
    let edges: Arc<dyn Edges> = Arc::clone(edges) as Arc<dyn Edges>;
    runtime()
        .block_on(inner.run(request, edges, stop.clone()))
        .ending
}

fn done(text: &str) -> Ending {
    Ending::Done {
        text: text.to_owned(),
    }
}

/// The words a failed run ended with; a run that ended another way is a
/// failed test.
fn failed_text(ending: Ending) -> String {
    match ending {
        Ending::Failed { text } => text,
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[rstest]
fn a_run_whose_model_answers_ends_done_with_its_last_text(
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(Recording::new());
    assert_eq!(
        run_with(&inner(name, &steps()), request(), &edges),
        done("done")
    );
}

#[rstest]
#[case("context")]
#[case("permit")]
#[case("ask")]
#[case("entry")]
fn line_1_a_run_always_ends_whichever_edge_errs(
    #[case] which: &str,
    #[values("the fake", "ours")] name: &str,
) {
    let ending = run_with(&inner(name, &steps()), request(), &Arc::new(broken(which)));
    assert!(
        matches!(
            ending,
            Ending::Done { .. } | Ending::Failed { .. } | Ending::Stopped
        ),
        "{name}, {which}: {ending:?}"
    );
}

#[rstest]
fn line_2_a_model_request_that_fails_ends_the_run_failed_with_its_words(
    #[values("the fake", "ours")] name: &str,
) {
    // One turn is recorded, but the run asks twice: the request after the
    // tool call has no reply to answer it.
    let script = vec![tool("tell", json!({ "to": "ana", "text": "hello" }))];
    let edges = Arc::new(Recording::new());
    let text = failed_text(run_with(&inner(name, &script), request(), &edges));
    assert!(!text.is_empty(), "{name}");
}

#[test]
fn line_2_a_model_that_cannot_be_opened_is_a_failed_run_with_its_words() {
    let edges = Arc::new(Recording::new());
    // ours: a provider the profiles do not know.
    let ours: Arc<dyn Loop> = Arc::new(replay::loop_for(&steps()));
    let mut asked = request();
    asked.model = Model {
        provider: String::from("nosuch"),
        model: String::from("x"),
    };
    assert!(!failed_text(run_with(&ours, asked, &edges)).is_empty());
    // the fake: a script with no turn to take.
    let fake: Arc<dyn Loop> = Arc::new(FakeLoop::new(Vec::new()));
    assert!(!failed_text(run_with(&fake, request(), &edges)).is_empty());
}

#[rstest]
fn line_3_the_context_is_asked_before_every_model_request(
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(Recording::new());
    run_with(&inner(name, &steps()), request(), &edges);
    assert_eq!(
        edges.contexts(),
        2,
        "{name}: one request for the tool call, one for the answer"
    );
    assert!(edges.at("context") < edges.at("permit tell"), "{name}");
}

#[rstest]
fn line_3_a_context_that_errs_sends_no_request_and_fails_the_run_with_its_words(
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(Recording {
        context: Mode::Fails,
        ..Recording::new()
    });
    let ending = run_with(&inner(name, &steps()), request(), &edges);
    assert_eq!(
        ending,
        Ending::Failed {
            text: String::from("no context today")
        },
        "{name}"
    );
    assert_eq!(
        edges.at("permit tell"),
        None,
        "{name}: no tool call followed"
    );
}

/// `CHAR-run`: the instructions go first in every request, and are no entry of
/// the session.
#[test]
fn line_3_every_model_request_begins_with_the_runs_instructions() {
    let edges = Arc::new(Recording::new());
    let (ours, wire) = replay::ours_and_wire(&steps(), replay::reply);
    let ours: Arc<dyn Loop> = Arc::new(ours);

    run_with(&ours, request(), &edges);

    let first: Vec<Value> = wire
        .messages()
        .iter()
        .map(|messages| messages[0].clone())
        .collect();
    let instructions = json!({ "role": "system", "content": "You are a test." });
    assert_eq!(first, [instructions.clone(), instructions]);
    assert!(
        edges
            .entries()
            .iter()
            .all(|entry| !entry.to_string().contains("You are a test."))
    );
}

#[test]
fn line_3_the_model_gets_the_context_the_core_built() {
    // The loop sends a request; the recorded run under it sees what the core
    // answered. A context the core cut keeps its place in the order.
    let edges = Arc::new(Recording::new());
    run_with(&inner("ours", &steps()), request(), &edges);
    let messages: Vec<Value> = edges
        .entries()
        .iter()
        .filter_map(|entry| entry.get("message").cloned())
        .collect();
    assert!(messages.len() >= 3, "{messages:?}");
}

#[rstest]
fn line_4_permission_is_asked_before_a_tools_step(#[values("the fake", "ours")] name: &str) {
    let edges = Arc::new(Recording::new());
    run_with(&inner(name, &steps()), request(), &edges);
    let (permit, ask) = (edges.at("permit tell"), edges.at("ask tell"));
    assert!(
        permit.is_some() && permit < ask,
        "{name}: {:?}",
        edges.order()
    );
}

#[rstest]
fn line_4_a_reason_blocks_the_step_and_the_run_goes_on(#[values("the fake", "ours")] name: &str) {
    let edges = Arc::new(Recording {
        refuse: Some(String::from("not today")),
        ..Recording::new()
    });
    let ending = run_with(&inner(name, &steps()), request(), &edges);
    assert_eq!(
        edges.at("ask tell"),
        None,
        "{name}: the step did not happen"
    );
    assert_eq!(ending, done("done"), "{name}");
    let kept = serde_json::to_string(&edges.entries()).expect("JSON");
    assert!(kept.contains("not today"), "{name}: the model was told why");
}

#[rstest]
#[case("ask")]
#[case("permit")]
fn line_5_a_step_that_fails_or_a_permit_that_errs_is_the_tools_error_and_the_run_goes_on(
    #[case] which: &str,
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(broken(which));
    assert_eq!(
        run_with(&inner(name, &steps()), request(), &edges),
        done("done")
    );
    let kept = serde_json::to_string(&edges.entries()).expect("JSON");
    assert!(kept.contains("the device said no"), "{name}: {kept}");
}

#[rstest]
fn line_6_each_kept_message_is_an_entry_in_order_before_the_run_ends(
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(Recording::new());
    run_with(&inner(name, &steps()), request(), &edges);
    let roles: Vec<String> = edges
        .entries()
        .iter()
        .filter(|entry| entry.get("type") == Some(&json!("message")))
        .filter_map(|entry| entry.pointer("/message/role").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        roles,
        ["user", "assistant", "toolResult", "assistant"],
        "{name}"
    );
}

#[rstest]
fn line_6_an_entry_that_errs_ends_the_run_failed(#[values("the fake", "ours")] name: &str) {
    let edges = Arc::new(Recording {
        entry: Mode::Fails,
        ..Recording::new()
    });
    let text = failed_text(run_with(&inner(name, &steps()), request(), &edges));
    assert!(text.contains("the entry was refused"), "{name}: {text}");
    assert!(edges.at("entry").is_some(), "{name}");
}

#[rstest]
fn line_7_a_stop_before_the_run_ends_it_stopped_with_no_request_made(
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(Recording::new());
    let stop = Stop::new();
    stop.stop();
    stop.stop();
    let ending = run_stopped(&inner(name, &steps()), request(), &edges, &stop);
    assert_eq!(ending, Ending::Stopped, "{name}");
    assert_eq!(edges.contexts(), 0, "{name}");
}

#[rstest]
fn line_7_a_stop_during_the_run_ends_it_soon_and_never_done(
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(Recording::new());
    let stop = Stop::new();
    *edges.stop_at_permit.lock().expect("the lock") = Some(stop.clone());
    let ending = run_stopped(&inner(name, &steps()), request(), &edges, &stop);
    assert!(!matches!(ending, Ending::Done { .. }), "{name}: {ending:?}");
    assert_eq!(
        edges.at("ask tell"),
        None,
        "{name}: the step did not happen"
    );
}

#[rstest]
fn line_8_the_loop_opens_no_file_of_its_own_and_asks_the_core_for_every_device_step(
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(Recording::new());
    let mut asked = request();
    // A working folder that is not there: a loop that opened a file of its
    // own under it could not run. The recorded run makes no socket, so the
    // one device step left is the question to the core.
    asked.cwd = PathBuf::from("/thread-flow/no/such/folder");
    assert_eq!(
        run_with(&inner(name, &steps()), asked, &edges),
        done("done")
    );
    assert!(
        edges.at("ask tell").is_some(),
        "{name}: the step did not reach the core: {:?}",
        edges.order()
    );
}

#[rstest]
fn a_tool_the_run_was_not_given_is_the_models_error_and_the_run_goes_on(
    #[values("the fake", "ours")] name: &str,
) {
    let edges = Arc::new(Recording::new());
    let mut asked = request();
    asked.tools = vec![Tool::Read];
    assert_eq!(
        run_with(&inner(name, &steps()), asked, &edges),
        done("done")
    );
    assert_eq!(edges.at("ask tell"), None, "{name}");
}
