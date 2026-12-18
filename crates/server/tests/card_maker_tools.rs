// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The card maker's three tools, `draft`, `ask` and `ready`, on rig: each
//! one is a question to the core, and the card maker's turn ends when it
//! asks the person something. Also the weaver's `add-weave`, whose call is a
//! question to the core in the same way (`WEAVE-propose-tool`). Ported from the model host's TypeScript tests
//! of Nov 22, 2026; a recorded run calls the tools, and no test reaches the
//! network.

#[path = "common/replay.rs"]
mod replay;

use futures::future::BoxFuture;
use replay::{text, tool};
use rstest::rstest;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use thread_flow_domain::usage::ModelUse;
use thread_flow_ports::host::{Ending, HostError, Outcome, Question, SaidIn, Tool, WeaveNeed};
use thread_flow_server::inner::fake::Step;
use thread_flow_server::inner::steps::{defs, place};
use thread_flow_server::inner::{Edges, Loop, LoopRequest, Stop};

/// Edges that answer each question with `answer`, allow every tool call
/// unless `permit` says why not, and record what the run asked and kept.
struct Core {
    answer: Outcome,
    permit: Option<String>,
    asked: Mutex<Vec<Question>>,
    permits: Mutex<Vec<String>>,
    entries: Mutex<Vec<Value>>,
}

impl Core {
    fn answering(answer: Outcome) -> Core {
        Core {
            answer,
            permit: None,
            asked: Mutex::new(Vec::new()),
            permits: Mutex::new(Vec::new()),
            entries: Mutex::new(Vec::new()),
        }
    }

    fn asked(&self) -> Vec<Question> {
        self.asked.lock().expect("the lock").clone()
    }

    /// The tool results the model was told, as (text, whether an error).
    fn results(&self) -> Vec<(String, bool)> {
        self.entries
            .lock()
            .expect("the lock")
            .iter()
            .filter_map(|entry| entry.get("message"))
            .filter(|message| message["role"] == "toolResult")
            .map(|message| {
                let text = message["content"][0]["text"].as_str().unwrap_or("");
                (text.to_owned(), message["isError"] == json!(true))
            })
            .collect()
    }
}

impl Edges for Core {
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>> {
        Box::pin(async move { Ok(messages) })
    }

    fn permit(&self, tool: &str, _args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        self.permits.lock().expect("the lock").push(tool.to_owned());
        let refused = self.permit.clone();
        Box::pin(async move { Ok(refused) })
    }

    fn ask(&self, question: Question) -> BoxFuture<'_, Result<Outcome, String>> {
        self.asked.lock().expect("the lock").push(question);
        let answer = self.answer.clone();
        Box::pin(async move { Ok(answer) })
    }

    fn entry(&self, entry: Value) -> Result<(), String> {
        self.entries.lock().expect("the lock").push(entry);
        Ok(())
    }

    fn used(&self, _used: ModelUse) -> Result<(), String> {
        Ok(())
    }
}

/// Runs the recorded `steps` with the card maker's tools against `core`.
fn run(core: &Arc<Core>, steps: Vec<Step>, tools: Vec<Tool>) -> Ending {
    let request = LoopRequest {
        run: String::from("draft-0"),
        cwd: PathBuf::from("/work"),
        system: String::from("You make cards."),
        prompt: String::from("ask everyone to come"),
        model: replay::model(),
        tools,
        entries: Vec::new(),
    };
    let edges: Arc<dyn Edges> = Arc::clone(core) as Arc<dyn Edges>;
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(replay::loop_for(&steps).run(request, edges, Stop::new()))
        .ending
}

fn maker_tools() -> Vec<Tool> {
    vec![Tool::Draft, Tool::Ask, Tool::Ready]
}

fn draft(core: &Arc<Core>, args: Value) -> Vec<Question> {
    run(core, vec![tool("draft", args), text("ok")], maker_tools());
    core.asked()
}

fn done() -> Arc<Core> {
    Arc::new(Core::answering(Outcome::Done))
}

#[test]
fn draft_asks_the_core_with_only_the_fields_it_was_given() {
    let core = done();
    let args = json!({ "title": "Invite sixty guests", "needs": ["write text"], "uses": [0, 3] });
    assert_eq!(
        draft(&core, args),
        [Question::Draft {
            title: Some(String::from("Invite sixty guests")),
            brief: None,
            needs: Some(vec![String::from("write text")]),
            uses: Some(vec![0, 3]),
            weave: None,
        }]
    );
    assert_eq!(
        core.results()[0],
        (String::from("The card was updated."), false)
    );
}

#[test]
fn draft_with_a_brief_alone_asks_for_the_brief_alone() {
    let core = done();
    assert_eq!(
        draft(&core, json!({ "brief": "why and what" })),
        [Question::Draft {
            title: None,
            brief: Some(String::from("why and what")),
            needs: None,
            uses: None,
            weave: None,
        }]
    );
}

#[test]
fn draft_leaves_an_empty_title_out_and_keeps_an_empty_list() {
    let core = done();
    assert_eq!(
        draft(&core, json!({ "title": "", "needs": [], "uses": [] })),
        [Question::Draft {
            title: None,
            brief: None,
            needs: Some(Vec::new()),
            uses: Some(Vec::new()),
            weave: None,
        }]
    );
}

#[test]
fn draft_tells_the_model_the_cores_reason_when_the_draft_is_refused() {
    let core = Arc::new(Core::answering(Outcome::Refused {
        reason: String::from("there is no card 9"),
    }));
    let ending = run(
        &core,
        vec![tool("draft", json!({ "uses": [9] })), text("sorry")],
        maker_tools(),
    );
    assert_eq!(
        ending,
        Ending::Done {
            text: String::from("sorry")
        }
    );
    let (said, failed) = core.results()[0].clone();
    assert!(failed && said.contains("there is no card 9"), "{said}");
}

#[test]
fn draft_tells_the_model_the_cores_failure() {
    let core = Arc::new(Core::answering(Outcome::Failed {
        error: HostError::Never,
        text: String::from("the card is not a draft"),
    }));
    run(
        &core,
        vec![tool("draft", json!({ "brief": "b" })), text("ok")],
        maker_tools(),
    );
    let (said, failed) = core.results()[0].clone();
    assert!(failed && said.contains("the card is not a draft"), "{said}");
}

#[rstest]
#[case(json!({ "needs": "write text" }))]
#[case(json!({ "needs": [1] }))]
#[case(json!({ "uses": ["1"] }))]
#[case(json!({ "uses": [-1] }))]
#[case(json!({ "uses": [1.5] }))]
fn draft_refuses_a_list_that_is_not_a_list_and_asks_nothing(#[case] args: Value) {
    let core = done();
    assert_eq!(draft(&core, args.clone()), [], "{args}");
    assert!(core.results()[0].1, "the model was told: {args}");
}

#[test]
fn ask_puts_the_question_to_the_core_and_ends_the_turn() {
    let core = done();
    let ending = run(
        &core,
        vec![
            tool(
                "draft",
                json!({ "title": "Invite guests", "needs": ["write text"] }),
            ),
            tool("ask", json!({ "question": "How many guests?" })),
            // The script must not be read past the question.
            text("never said"),
        ],
        maker_tools(),
    );
    assert_eq!(
        core.asked().last(),
        Some(&Question::AskPerson {
            question: String::from("How many guests?")
        })
    );
    assert_eq!(
        ending,
        Ending::Done {
            text: String::new()
        }
    );
    let kept = serde_json::to_string(&*core.entries.lock().expect("the lock")).expect("JSON");
    assert!(!kept.contains("never said"));
    assert!(kept.contains("The question was put to the person"));
}

#[test]
fn ask_without_a_question_asks_nothing() {
    let core = done();
    run(
        &core,
        vec![tool("ask", json!({})), text("ok")],
        maker_tools(),
    );
    assert!(core.asked().is_empty());
    assert!(core.results()[0].1);
}

#[test]
fn ask_does_not_end_the_turn_when_the_core_refuses_the_question() {
    let core = Arc::new(Core::answering(Outcome::Refused {
        reason: String::from("the question is empty"),
    }));
    let ending = run(
        &core,
        vec![
            tool("ask", json!({ "question": " " })),
            text("I will try again"),
        ],
        maker_tools(),
    );
    assert_eq!(
        ending,
        Ending::Done {
            text: String::from("I will try again")
        }
    );
    let (said, failed) = core.results()[0].clone();
    assert!(failed && said.contains("the question is empty"), "{said}");
}

#[test]
fn ready_tells_the_core_the_draft_has_enough_and_the_run_goes_on() {
    let core = done();
    let ending = run(
        &core,
        vec![
            tool("draft", json!({ "brief": "b" })),
            tool("ready", json!({})),
            text("all set"),
        ],
        maker_tools(),
    );
    assert_eq!(core.asked().last(), Some(&Question::Ready));
    assert_eq!(
        ending,
        Ending::Done {
            text: String::from("all set")
        }
    );
    assert_eq!(*core.permits.lock().expect("the lock"), ["draft", "ready"]);
}

#[test]
fn a_call_the_core_refuses_is_not_run_and_the_model_is_told_why() {
    let core = Arc::new(Core {
        permit: Some(String::from("the permissions never allow this")),
        ..Core::answering(Outcome::Done)
    });
    run(
        &core,
        vec![tool("draft", json!({ "brief": "b" })), text("ok")],
        maker_tools(),
    );
    assert!(core.asked().is_empty());
    let (said, failed) = core.results()[0].clone();
    assert!(failed && said.contains("never allow"), "{said}");
}

#[test]
fn a_tool_a_run_was_not_given_is_not_there_for_the_model_to_call() {
    let core = done();
    run(
        &core,
        vec![tool("ready", json!({})), text("ok")],
        vec![Tool::Read],
    );
    assert!(core.asked().is_empty());
    assert!(core.results()[0].1);
}

fn add_weave(core: &Arc<Core>, args: Value) -> Vec<Question> {
    run(
        core,
        vec![tool("add-weave", args), text("ok")],
        vec![Tool::AddWeave],
    );
    core.asked()
}

fn in_the_folder(path: &str) -> String {
    place(Path::new("/work"), Path::new(path))
        .display()
        .to_string()
}

/// `add-weave` asks the core to add the weave with its name, its file in the working folder,
/// its port, and each need with where it is stated (`WEAVE-propose-tool`).
#[test]
fn add_weave_asks_the_core_with_the_file_in_the_folder_and_each_need() {
    let core = done();
    let args = json!({
        "name": "Design loop",
        "file": "weaves/loop.stol.json",
        "port": 8123,
        "needs": [
            { "what": "git", "said_in": "weave" },
            { "what": "OPENROUTER_API_KEY", "said_in": "character" }
        ]
    });
    assert_eq!(
        add_weave(&core, args),
        [Question::AddWeave {
            name: String::from("Design loop"),
            file: in_the_folder("weaves/loop.stol.json"),
            port: Some(8123),
            needs: vec![
                WeaveNeed {
                    what: String::from("git"),
                    said_in: SaidIn::Weave,
                },
                WeaveNeed {
                    what: String::from("OPENROUTER_API_KEY"),
                    said_in: SaidIn::Character,
                },
            ],
        }]
    );
    assert_eq!(
        core.results(),
        [(String::from("The weave is added."), false)]
    );
}

/// A call that names no port asks for any free port (`WEAVE-propose-tool`).
#[test]
fn add_weave_with_no_port_asks_for_any_free_port() {
    let core = done();
    let args = json!({ "name": "Loop", "file": "loop.stol.json", "needs": [] });
    assert_eq!(
        add_weave(&core, args),
        [Question::AddWeave {
            name: String::from("Loop"),
            file: in_the_folder("loop.stol.json"),
            port: None,
            needs: Vec::new(),
        }]
    );
}

/// A port that is no port, needs that are no list, and a need that does not say where it
/// is stated ask the core nothing (`WEAVE-propose-tool`).
#[rstest]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "port": 0, "needs": [] }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "port": 65536, "needs": [] }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "port": "any", "needs": [] }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "needs": "git" }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json" }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "needs": [{ "what": "git" }] }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "needs": [{ "what": "git", "said_in": "me" }] }))]
fn add_weave_refuses_arguments_that_do_not_fit_and_asks_nothing(#[case] args: Value) {
    let core = done();
    assert!(add_weave(&core, args).is_empty());
    assert!(
        core.results()
            .iter()
            .all(|(text, failed)| *failed && text.starts_with("error:"))
    );
}

/// `weaves` is declared with no argument (`WEAVE-list-tool`).
#[test]
fn weaves_is_declared_with_no_arguments() {
    let declared = defs(&[Tool::Weaves]);
    assert_eq!(declared.len(), 1);
    assert_eq!(declared[0].name, "weaves");
    assert_eq!(
        declared[0].arguments,
        json!({ "type": "object", "properties": {} })
    );
}

/// `weaves` asks the core for the list, and the model reads its lines (`WEAVE-list-tool`).
#[test]
fn weaves_reads_the_list_from_the_core() {
    let core = Arc::new(Core::answering(Outcome::Lines {
        lines: vec![String::from("one"), String::from("two")],
        more: false,
    }));
    run(
        &core,
        vec![tool("weaves", json!({})), text("ok")],
        vec![Tool::Weaves],
    );
    assert_eq!(core.asked(), [Question::Weaves]);
    assert_eq!(core.results(), [(String::from("one\ntwo"), false)]);
}

/// A character without `weaves` is told what it is told of any tool it was not given
/// (`WEAVE-list-tool`).
#[test]
fn weaves_is_refused_to_a_run_that_was_not_given_it() {
    let told = |name: &str| {
        let core = done();
        run(
            &core,
            vec![tool(name, json!({})), text("ok")],
            vec![Tool::Read],
        );
        assert!(core.asked().is_empty());
        let (said, failed) = core.results()[0].clone();
        assert!(failed, "{said}");
        said.replace(name, "TOOL")
    };
    assert_eq!(told("weaves"), told("ready"));
}
