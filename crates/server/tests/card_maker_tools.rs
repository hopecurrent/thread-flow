// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The card maker's three tools, `draft`, `ask` and `ready`, on rig: each
//! one is a question to the core, and the card maker's turn ends when it
//! asks the person something. Also the weaver's `add-weave`, whose call is a
//! question to the core in the same way (`WEAVE-propose-tool`), after the program checks the
//! weave with a stand-in for `stol` (`WEAVE-propose-check`). Ported from the model host's TypeScript tests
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
use thread_flow_server::weave_check::{self, KeptStol, StolSaid};
use thread_flow_service::permissions::{CHECKED_BY, weave_summary};
use thread_flow_testkit::program::program;

/// Edges that answer each question with `answer`, allow every tool call
/// unless `permit` says why not, and record what the run asked and kept.
struct Core {
    answer: Outcome,
    permit: Option<String>,
    /// The `stol` the program checks a proposed weave with, when one is kept.
    stol: Option<KeptStol>,
    asked: Mutex<Vec<Question>>,
    permits: Mutex<Vec<String>>,
    permitted: Mutex<Vec<Value>>,
    entries: Mutex<Vec<Value>>,
}

impl Core {
    fn answering(answer: Outcome) -> Core {
        Core {
            answer,
            permit: None,
            stol: None,
            asked: Mutex::new(Vec::new()),
            permits: Mutex::new(Vec::new()),
            permitted: Mutex::new(Vec::new()),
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

    fn permit(&self, tool: &str, args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        self.permits.lock().expect("the lock").push(tool.to_owned());
        self.permitted.lock().expect("the lock").push(args.clone());
        let refused = self.permit.clone();
        Box::pin(async move { Ok(refused) })
    }

    fn check_weave(&self, folder: &Path, file: &Path) -> BoxFuture<'_, StolSaid> {
        let said = weave_check::check(self.stol.as_ref(), folder, file);
        Box::pin(async move { said })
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
    run_in(core, steps, tools, Path::new("/work"))
}

/// The same, in the working folder `cwd`.
fn run_in(core: &Arc<Core>, steps: Vec<Step>, tools: Vec<Tool>, cwd: &Path) -> Ending {
    let request = LoopRequest {
        run: String::from("draft-0"),
        cwd: cwd.to_path_buf(),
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

// The stand-ins for `stol check FILE`: one finds a fault and says so on its standard error,
// one finds none.

/// Ends 1 with a fault on its standard error, as `stol check` does.
const FINDS_A_FAULT: &str = r#"echo "loop.stol.json: state 'gone' is not defined" >&2
exit 1
"#;

/// Ends 0 and says nothing.
const FINDS_NONE: &str = "exit 0\n";

/// A working folder of a test's own that holds `loop.stol.json`, and a `stol` stand-in
/// beside it that runs `body`, kept as the release `v9.9.9`.
fn folder_and_stol(test: &str, body: &str) -> (PathBuf, KeptStol) {
    let root = std::env::temp_dir().join(format!(
        "thread-flow-add-weave-{test}-{}",
        std::process::id()
    ));
    drop(std::fs::remove_dir_all(&root));
    let work = root.join("work");
    std::fs::create_dir_all(&work).expect("the working folder");
    std::fs::write(work.join("loop.stol.json"), "{}").expect("the weave's file");
    let path = program(root.join("stol").join("stol"), body);
    let version = String::from("v9.9.9");
    (work, KeptStol { path, version })
}

/// `add-weave` in `work`, with `stol` kept or none; what the core was asked, and the line
/// the person would read of the permit's arguments, when the core was asked to permit it.
fn add_weave_checked(work: &Path, stol: Option<KeptStol>) -> (Arc<Core>, Option<String>) {
    let core = Arc::new(Core {
        stol,
        ..Core::answering(Outcome::Done)
    });
    let args = json!({ "name": "Loop", "file": "loop.stol.json", "needs": [
        { "what": "git", "said_in": "weave" }
    ] });
    run_in(
        &core,
        vec![tool("add-weave", args), text("ok")],
        vec![Tool::AddWeave],
        work,
    );
    let line = core
        .permitted
        .lock()
        .expect("the lock")
        .first()
        .map(|args| weave_summary(args).expect("a line the person reads"));
    (core, line)
}

/// A `stol` that finds a fault stops the call: nothing is proposed or asked, and the run
/// reads `stol`'s own words (`WEAVE-propose-check`).
#[test]
fn add_weave_that_stol_refuses_proposes_nothing_and_the_run_reads_its_words() {
    let (work, stol) = folder_and_stol("refused", FINDS_A_FAULT);
    let (core, line) = add_weave_checked(&work, Some(stol));
    assert_eq!(line, None);
    assert!(core.asked().is_empty());
    let results = core.results();
    assert!(results[0].1);
    assert!(
        results[0]
            .0
            .contains("loop.stol.json: state 'gone' is not defined"),
        "{results:?}"
    );
}

/// A `stol` that finds no fault lets the call be proposed, and the person's line says
/// which release checked it (`WEAVE-propose-check`).
#[test]
fn add_weave_that_stol_passes_is_proposed_as_checked() {
    let (work, stol) = folder_and_stol("passed", FINDS_NONE);
    let (core, line) = add_weave_checked(&work, Some(stol));
    let line = line.expect("the call was put to the core");
    assert!(line.contains("; checked by stol v9.9.9;"), "{line}");
    assert!(
        line.ends_with("it may reach: git (only the character says)"),
        "{line}"
    );
    assert_eq!(core.asked().len(), 1);
}

/// With no `stol` kept, the call is proposed, and the person's line says nothing checked
/// it (`WEAVE-propose-unchecked`, `WEAVE-propose-claim`).
#[test]
fn add_weave_with_no_stol_kept_is_proposed_as_not_checked() {
    let (work, _) = folder_and_stol("none", FINDS_NONE);
    let (core, line) = add_weave_checked(&work, None);
    let line = line.expect("the call was put to the core");
    assert!(
        line.contains("; not checked: no stol is kept on this device;"),
        "{line}"
    );
    assert_eq!(core.asked().len(), 1);
}

/// A model that says the weave was checked is not believed: only the host writes it
/// (`WEAVE-propose-check`).
#[test]
fn add_weave_drops_a_check_the_model_claims() {
    let core = done();
    let args = json!({ "name": "Loop", "file": "loop.stol.json", "needs": [], CHECKED_BY: "v1" });
    add_weave(&core, args);
    let permitted = core.permitted.lock().expect("the lock").clone();
    assert_eq!(permitted[0].get(CHECKED_BY), None);
}

/// A weave of `name`, built in a folder of its own under the system's temporary folder by
/// `stol new NAME`, which writes a weave `stol check` accepts from its first commit. The
/// `stol` is the one `STOL` names, else the one on `PATH` (`D:/hopecurrent/tools/bin/weave`
/// on this desk); where no `stol` with `new` is on the path, the same scaffold is written
/// here, so the test runs where no stol is kept.
fn weave_built_by_stol_new(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "thread-flow-add-weave-new-{name}-{}",
        std::process::id()
    ));
    drop(std::fs::remove_dir_all(&root));
    std::fs::create_dir_all(&root).expect("the folder");
    let woven = root.join(name);
    if !scaffold_by_stol(&root, name) {
        scaffold_here(&woven, name);
    }
    woven
}

/// Runs `stol new NAME` in `root`, and says whether it wrote the scaffold. The stol is the
/// one `STOL` names, else `stol` on the path.
fn scaffold_by_stol(root: &Path, name: &str) -> bool {
    let stol = std::env::var_os("STOL").unwrap_or_else(|| "stol".into());
    std::process::Command::new(stol)
        .arg("new")
        .arg(name)
        .current_dir(root)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Writes the scaffold `stol new NAME` writes, for a machine that keeps no stol: the folders
/// a weave grows into, and the weave and case it starts from.
fn scaffold_here(woven: &Path, name: &str) {
    for folder in ["cases", "leaves", "lib", "guidelines", "prompts"] {
        std::fs::create_dir_all(woven.join(folder)).expect("the scaffold's folders can be made");
    }
    std::fs::write(woven.join(format!("{name}.stol.json")), SCAFFOLD_WEAVE)
        .expect("the scaffold's weave can be written");
    std::fs::write(
        woven.join("cases/a-record-is-taken-in.json"),
        SCAFFOLD_CASE.replace("walk-through", name),
    )
    .expect("the scaffold's case can be written");
}

/// The weave `stol new` writes: one state and one way out, a record posted to it going from
/// `new` to `done`.
const SCAFFOLD_WEAVE: &str = r#"{
  "$schema": "https://raw.githubusercontent.com/hopecurrent/stol/main/schema/weavecode.schema.json",
  "weavecode": 0.1,
  "why": "walk-through takes a record in and lets it rest: the least weave that runs, to grow into the weave you mean.",
  "start": "new",
  "state": {
    "new": {
      "why": "A record that was just posted, and nothing has been done with it yet; its one way out sends it on to done, where it rests.",
      "move": [{ "go": "done" }]
    },
    "done": {
      "why": "The record has been taken in, and the weave has nothing more to do with it.",
      "rests": "finished"
    }
  }
}
"#;

/// The one case `stol new` writes.
const SCAFFOLD_CASE: &str = r#"{ "weave": "../walk-through.stol.json",
  "why": "A record posted to the weave goes from its start to where it rests.",
  "post": [ {"id": "r1"} ],
  "expect": { "r1": {"trace": ["new", "done"], "rests": "finished"} } }
"#;

/// The kept `stol` of the pinned release passes a weave the test builds for itself with
/// `stol new`, and the line says it checked it (`WEAVE-propose-check`).
#[test]
#[ignore = "needs the binary cargo xtask stol fetches (THREAD_FLOW_STOL_DATA), and a `stol` with `new` on PATH"]
fn add_weave_is_checked_by_the_kept_stol() {
    let data = std::env::var_os("THREAD_FLOW_STOL_DATA").expect("THREAD_FLOW_STOL_DATA");
    let kept = KeptStol::of(Path::new(&data)).expect("the pin reads");
    let weaves = weave_built_by_stol_new("walk-through");
    let core = Arc::new(Core {
        stol: Some(kept.clone()),
        ..Core::answering(Outcome::Done)
    });
    let args = json!({ "name": "Walk", "file": "walk-through.stol.json", "needs": [] });
    run_in(
        &core,
        vec![tool("add-weave", args), text("ok")],
        vec![Tool::AddWeave],
        &weaves.canonicalize().expect("the weave's folder"),
    );
    let permitted = core.permitted.lock().expect("the lock").clone();
    assert_eq!(permitted[0][CHECKED_BY], json!(kept.version));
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

/// `look-up` is declared with the one argument it needs (`RUN-look-up`).
#[test]
fn look_up_is_declared_with_its_query() {
    let declared = defs(&[Tool::LookUp]);
    assert_eq!(declared.len(), 1);
    assert_eq!(declared[0].name, "look-up");
    assert_eq!(declared[0].arguments["required"], json!(["query"]));
}

/// `look-up` asks the core with the query, and the model reads the passages (`RUN-look-up`).
#[test]
fn look_up_reads_the_passages_from_the_core() {
    let core = Arc::new(Core::answering(Outcome::Lines {
        lines: vec![String::from("From glossary.md:"), String::from("a weave")],
        more: false,
    }));
    run(
        &core,
        vec![tool("look-up", json!({"query": "weave"})), text("ok")],
        vec![Tool::LookUp],
    );
    assert_eq!(
        core.asked(),
        [Question::LookUp {
            query: String::from("weave")
        }]
    );
    assert_eq!(
        core.results(),
        [(
            String::from(
                "From glossary.md:
a weave"
            ),
            false
        )]
    );
}

/// A `look-up` with no words to look for is refused before the core is asked (`RUN-look-up`).
#[rstest::rstest]
#[case(json!({}))]
#[case(json!({"query": "  "}))]
fn look_up_without_a_query_asks_nothing(#[case] args: Value) {
    let core = done();
    run(
        &core,
        vec![tool("look-up", args), text("ok")],
        vec![Tool::LookUp],
    );
    assert!(core.asked().is_empty());
    let (said, failed) = core.results()[0].clone();
    assert!(failed && said.starts_with("error:"), "{said}");
}
