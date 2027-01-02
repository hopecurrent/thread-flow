// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    dead_code,
    reason = "each test file uses its own part of these helpers"
)]
//! What a person does with the running program: the real `thread-flow-hub`
//! over a data folder of the test's own, the intents the screens send, the
//! card as the screens show it, a stand-in for the model's host that keeps
//! what it was asked, and one tiny weave the real `stol` runs.

use crate::common::{Scratch, git, put};
use crate::replay;
use axum::extract::State;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thread_flow_domain::resource::{Kind, Resource, Source};
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::{Location, Store as _};
use thread_flow_service::resources::{Folder, MergePolicy};
use thread_flow_testkit::program::{ask_to_stop, program, stoppable};

const TOKEN: &str = "a-persons-token-0123456789abcdef0123";

/// The store's file name in the data folder (`crates/server/src/run.rs`,
/// `PROG-data-folder`): the program reads the folders it holds from here.
const STORE: &str = "thread-flow.sqlite";

/// Writes the folder `id` into the program's store at `data`, before the
/// program opens it: the app adds no folder at runtime
/// (`FOLDER-leaves-the-app`), so a test seeds the store itself.
fn keep_folder(data: &Path, id: &str, name: &str, path: &Path, branch: &str, gate: &[&str]) {
    let folder = Folder::new(
        id,
        name,
        Location::local(path),
        None,
        branch,
        gate.iter().map(|word| (*word).to_owned()).collect(),
        None,
        MergePolicy::Person,
        Source::User,
    )
    .expect("a folder");
    let resource = Resource::new(
        Kind::Folder,
        id,
        name,
        Source::User,
        folder.to_json().expect("json").into_bytes(),
        std::time::UNIX_EPOCH,
    )
    .expect("a resource");
    SqliteStore::open(&data.join(STORE))
        .expect("the store")
        .keep_resource(&resource)
        .expect("the folder is kept");
}

/// A repository of one commit on `main`, with a README, as the folder a test
/// hands the program.
fn make_repo(root: &Path) {
    std::fs::create_dir_all(root).expect("the person's folder");
    git(root, &["init", "--quiet", "--initial-branch=main"]);
    git(root, &["config", "user.name", "Tester"]);
    git(root, &["config", "user.email", "tester@example.invalid"]);
    put(&root.join("README"), "A folder.\n");
    git(root, &["add", "--all"]);
    git(root, &["commit", "--quiet", "-m", "the first commit"]);
}

/// How long a card may take to come to what a test waits for: the first
/// read of a record is two seconds after its send.
const PATIENCE: Duration = Duration::from_secs(60);

/// The stand-in for the model's host: the replies it still has, every
/// request a run sent it, with the key each came with, and how many times the
/// program warmed the model.
#[derive(Clone, Default)]
struct Model {
    replies: Arc<Mutex<VecDeque<String>>>,
    asked: Arc<Mutex<Vec<String>>>,
    keys: Arc<Mutex<Vec<String>>>,
    warmed: Arc<Mutex<usize>>,
}

/// Whether `asked` is the program's warm-up of a model on the device: one
/// token back and no tools (`DOOR-warm`).
fn is_warm_up(asked: &Value) -> bool {
    asked["max_tokens"] == 1 && asked["tools"].as_array().is_none_or(Vec::is_empty)
}

/// The recorded `reply` as a host that streams sends it when asked to
/// (`INF-stream`): one piece with the words or the tool calls and how it
/// ended, one with the usage, and the end.
fn streamed(reply: &str) -> String {
    let Ok(reply) = serde_json::from_str::<Value>(reply) else {
        return reply.to_owned();
    };
    let choice = &reply["choices"][0];
    let message = &choice["message"];
    let mut delta = json!({ "role": "assistant" });
    if let Some(words) = message["content"].as_str() {
        delta["content"] = json!(words);
    }
    if let Some(calls) = message["tool_calls"].as_array() {
        let pieces: Vec<Value> = calls
            .iter()
            .enumerate()
            .map(|(index, call)| {
                let mut piece = call.clone();
                piece["index"] = json!(index);
                piece
            })
            .collect();
        delta["tool_calls"] = json!(pieces);
    }
    let words = json!({
        "id": reply["id"],
        "object": "chat.completion.chunk",
        "model": reply["model"],
        "choices": [{ "index": 0, "delta": delta, "finish_reason": choice["finish_reason"] }],
    });
    let mut usage = reply.clone();
    usage["object"] = json!("chat.completion.chunk");
    usage["choices"] = json!([]);
    format!("data: {words}\n\ndata: {usage}\n\ndata: [DONE]\n\n")
}

async fn answer(
    State(model): State<Model>,
    headers: axum::http::HeaderMap,
    body: String,
) -> impl axum::response::IntoResponse {
    let asked: Value = serde_json::from_str(&body).unwrap_or_default();
    // A warm-up is no request of a run: it takes none of the recorded replies.
    if is_warm_up(&asked) {
        *model.warmed.lock().expect("the lock") += 1;
        return (
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            replay::reply(0, &replay::text("hi")),
        );
    }
    let key = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|key| key.to_str().ok())
        .unwrap_or_default();
    model.keys.lock().expect("the lock").push(key.to_owned());
    model.asked.lock().expect("the lock").push(body);
    let reply = model
        .replies
        .lock()
        .expect("the lock")
        .pop_front()
        .unwrap_or_default();
    if asked["stream"] == true {
        return (
            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
            streamed(&reply),
        );
    }
    (
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        reply,
    )
}

impl Model {
    /// Serves the replies in order, and gives the port.
    fn serve(&self) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        listener.set_nonblocking(true).expect("non-blocking");
        let model = self.clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime");
            runtime.block_on(async move {
                let app = axum::Router::new()
                    .route("/v1/chat/completions", axum::routing::post(answer))
                    .with_state(model);
                let listener = tokio::net::TcpListener::from_std(listener).expect("the listener");
                axum::serve(listener, app).await.expect("the server");
            });
        });
        port
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    listener.local_addr().expect("its address").port()
}

fn connect(port: u16) -> TcpStream {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => return stream,
            Err(err) => assert!(Instant::now() < until, "the program never listened: {err}"),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Writes a weave of one command at `weave/tiny.stol.json`. The command keeps
/// what it was handed in `weave/heard.json`, and its record finishes with
/// this title and body.
pub fn tiny_weave(scratch: &Scratch, title: &str, body: &str) {
    let folder = scratch.join("weave");
    std::fs::create_dir_all(folder.join("leaves")).expect("the weave's folder");
    let weave = json!({
        "weavecode": 0.1,
        "why": "Works a change out.",
        "start": "working",
        "state": {
            "working": {
                "take": "work",
                "move": [{ "completed": "worked" }, { "failed": "broken" }]
            },
            "worked": { "why": "The task is whole.", "rests": "finished" },
            "broken": { "why": "The command failed.", "rests": "failed" }
        }
    });
    std::fs::write(folder.join("tiny.stol.json"), weave.to_string()).expect("the weave");
    let record = json!({ "title": title, "body": body }).to_string();
    std::fs::write(folder.join("record.json"), record).expect("the record it ends with");
    let script =
        "here=$(dirname \"$0\")/..\ncat > \"$here/heard.json\"\ncat \"$here/record.json\"\n";
    drop(program(folder.join("leaves").join("work"), script));
}

/// Copies the folder `from` and all it holds to `to`, as the kept `stol`
/// binaries are taken into a test's data folder.
fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the copy's folder");
    for entry in std::fs::read_dir(from).expect("the folder can be listed") {
        let entry = entry.expect("the entry can be read");
        let to = to.join(entry.file_name());
        if entry.file_type().expect("its kind").is_dir() {
            copy_folder(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), &to).expect("the file is copied");
        }
    }
}

/// The settings operation that makes the shipped coder one of the person's
/// characters.
pub fn coder() -> Value {
    json!({
        "kind": "clone-character",
        "template": "coder",
        "id": "coder",
        "name": "Coder",
        "provider": "llamacpp",
        "model": "replay",
    })
}

/// The card maker's turn: it settles the draft, says it has enough, and ends.
pub fn card_maker(weave: &str) -> Vec<String> {
    let draft = json!({
        "title": "Add a greeting",
        "brief": "The folder greets whoever opens it.",
        "needs": ["write code"],
        "weave": weave,
    });
    vec![
        replay::reply(0, &replay::tool("draft", draft)),
        replay::reply(1, &replay::tool("ready", json!({}))),
        replay::reply(2, &replay::text("That is enough to go on.")),
    ]
}

/// The doer's turn: it writes the file and says so.
pub fn doer() -> Vec<String> {
    let write = json!({"path": "greeting.txt", "content": "hello\n"});
    vec![
        replay::reply(3, &replay::tool("write", write)),
        replay::reply(4, &replay::text("I wrote greeting.txt.")),
    ]
}

/// The words that give the program the sandbox the app's own source tree
/// installs, as the app's shell does (`app/src-tauri/src/locate.rs`). A
/// desk without it cannot run such a test, and the test says so rather than
/// wait for a program that refused to start.
pub fn sandboxed() -> Vec<String> {
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../app/node_modules/@anthropic-ai/sandbox-runtime/dist/cli.js");
    assert!(
        runtime.is_file(),
        "the sandbox runtime is installed (cargo xtask build packages): this desk has none at {}",
        runtime.display()
    );
    vec![String::from("--sandbox"), runtime.display().to_string()]
}

/// The person at the program: killed when the test ends however it ends.
pub struct Desk {
    child: Child,
    port: u16,
    views: BufReader<TcpStream>,
    model: Model,
    model_port: u16,
    scratch: Scratch,
}

impl Drop for Desk {
    fn drop(&mut self) {
        // The screen is closed and the program asked to stop, so it stops
        // the weave it runs.
        drop(self.views.get_ref().shutdown(std::net::Shutdown::Both));
        drop(ask_to_stop(&self.child));
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until && matches!(self.child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

impl Desk {
    /// Starts the program over `scratch`, with a model that answers `replies`
    /// in order.
    pub fn open(scratch: Scratch, replies: Vec<String>) -> Desk {
        Desk::open_with(scratch, replies, &[])
    }

    /// The same, with more words on the program's command line.
    pub fn open_with(scratch: Scratch, replies: Vec<String>, words: &[String]) -> Desk {
        Desk::open_all(scratch, replies, words, None)
    }

    /// The same, with a folder the program holds from its first breath: its
    /// repository is made here and its resource written into the program's
    /// own store before it opens it, because the app adds no folder at
    /// runtime (`FOLDER-leaves-the-app`).
    pub fn open_with_folder(
        scratch: Scratch,
        replies: Vec<String>,
        words: &[String],
        gate: &[&str],
    ) -> Desk {
        Desk::open_all(scratch, replies, words, Some(gate))
    }

    /// Starts the program, seeding a folder into its store first when a test
    /// wants one.
    fn open_all(
        scratch: Scratch,
        replies: Vec<String>,
        words: &[String],
        gate: Option<&[&str]>,
    ) -> Desk {
        let model = Model::default();
        model.replies.lock().expect("the lock").extend(replies);
        let model_port = model.serve();
        let data = scratch.join("data");
        let folder = scratch.join("work");
        std::fs::create_dir_all(&folder).expect("the working folder");
        std::fs::create_dir_all(&data).expect("the data folder");
        if let Some(gate) = gate {
            let root = scratch.join("code");
            make_repo(&root);
            keep_folder(&data, "code", "Code", &root, "main", gate);
        }
        // Only a test that runs a weave needs the binary.
        if let Some(kept) = std::env::var_os("THREAD_FLOW_STOL_DATA") {
            copy_folder(&PathBuf::from(kept).join("stol"), &data.join("stol"));
        }
        let port = free_port();
        // The design-loop weave's place: a fixture built here, not read from
        // the tree (`WEAVE-builtin`).
        let design_loop = thread_flow_testkit::scaffold::design_loop_place(
            &scratch.join("a-place-that-holds-the-weave"),
        );
        // Started so that it can be asked to stop as a person asks it.
        let child = stoppable(env!("CARGO_BIN_EXE_thread-flow-hub"))
            .args(["--data", &data.display().to_string()])
            .args(["--folder", &folder.display().to_string()])
            .args(["--port", &port.to_string(), "--model", "llamacpp/replay"])
            .args(["--log", "verbose"])
            .args(words)
            .env("HOME", scratch.path())
            .env("THREAD_FLOW_TOKEN", TOKEN)
            .env("THREAD_FLOW_DESIGN_LOOP", &design_loop)
            .env_remove("THREAD_FLOW_MODEL")
            .env(
                "LLAMACPP_API_BASE_URL",
                format!("http://127.0.0.1:{model_port}/v1"),
            )
            .env("LLAMACPP_API_KEY", "a-replay-key")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(scratch.join("program.log")).expect("the log file"))
            .spawn()
            .expect("the program starts");
        let mut stream = connect(port);
        let request = format!(
            "GET /views?screen=e2e HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nx-token: {TOKEN}\r\n\r\n"
        );
        stream
            .write_all(request.as_bytes())
            .expect("the views are asked for");
        stream.set_read_timeout(Some(PATIENCE)).expect("a timeout");
        Desk {
            child,
            port,
            views: BufReader::new(stream),
            model,
            model_port,
            scratch,
        }
    }

    /// Sends one intent, as a screen does.
    pub fn intent(&self, intent: &Value) {
        let body = intent.to_string();
        let mut stream = connect(self.port);
        let request = format!(
            "POST /intent HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nx-token: {TOKEN}\r\n\
             x-thread-flow-screen: e2e\r\ncontent-type: application/json\r\n\
             content-length: {}\r\nconnection: close\r\n\r\n{body}",
            self.port,
            body.len()
        );
        stream
            .write_all(request.as_bytes())
            .expect("the intent is sent");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).expect("the answer");
        assert!(answer.starts_with("HTTP/1.1 202"), "{intent}: {answer}");
    }

    /// Changes one thing in Settings.
    pub fn settings(&self, op: Value) {
        self.intent(&json!({ "kind": "settings", "op": op }));
    }

    /// Adds the tiny weave in Settings, and waits until it runs.
    pub fn add_the_weave(&mut self) {
        let port = free_port();
        self.settings(json!({
            "kind": "add-weave",
            "weave": {
                "id": "tiny",
                "name": "Tiny",
                "address": "",
                "runs": { "file": self.scratch.join("weave/tiny.stol.json"), "port": port },
            },
        }));
        self.view_once(&json!({ "kind": "weave", "id": "tiny" }), &|view| {
            view["kind"] == "weave" && view["start"] == "working"
        });
    }

    /// Where the folder the program was started with is, as
    /// [`Desk::open_with_folder`] made it and seeded into its store.
    pub fn folder_path(&self) -> PathBuf {
        self.scratch.join("code")
    }

    /// Says the first words of a new card to the card maker.
    pub fn say(&self, text: &str) {
        self.intent(&json!({ "kind": "say", "text": text, "request": "the-first-words" }));
    }

    /// Adds card 0 as it was drafted.
    pub fn add_the_card(&self) {
        self.intent(&json!({ "kind": "add-draft", "card": 0 }));
    }

    /// The view `wanted` names, once `is` holds of it.
    pub fn view_once(&mut self, wanted: &Value, is: &dyn Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + PATIENCE;
        let mut last = Value::Null;
        while Instant::now() < until {
            self.intent(&json!({ "kind": "show", "view": wanted }));
            last = self.answer();
            if last["kind"] == wanted["kind"] && is(&last) {
                return last;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let log = std::fs::read_to_string(self.scratch.join("program.log")).unwrap_or_default();
        let told: Vec<&str> = log
            .lines()
            .filter(|line| !line.contains(r#""level":"DEBUG""#))
            .collect();
        panic!(
            "it never came to that. The last view: {last:#}\nThe program said:\n{}",
            told.join("\n")
        );
    }

    /// Card 0 as its screen shows it, once `is` holds of it.
    pub fn card_once(&mut self, is: impl Fn(&Value) -> bool) -> Value {
        self.view_once(&json!({ "kind": "card", "number": 0 }), &is)
    }

    /// The answer to the intent just sent: the next view on the stream that
    /// is not the word that something changed, which goes to every screen
    /// and answers no intent. Taking that word for the answer would send the
    /// next ask while this one still waits, and on a system where a view
    /// takes long to make, such as Windows, where each git a card's view
    /// runs is a new process, the asks would pile up on the card's strand
    /// ahead of the card's own work.
    fn answer(&mut self) -> Value {
        loop {
            let view = self.next_view();
            if view["kind"] != "changed" {
                return view;
            }
        }
    }

    /// The next view on the stream, of any kind. An intent on a card may be
    /// handled before the one that makes the card and is then answered by no
    /// view of it, so whoever waits for one asks again after each view.
    fn next_view(&mut self) -> Value {
        loop {
            let mut line = String::new();
            let read = self.views.read_line(&mut line).expect("the views are read");
            assert!(read > 0, "the views ended");
            let view = line
                .trim_end()
                .strip_prefix("data:")
                .and_then(|data| serde_json::from_str::<Value>(data.trim_start()).ok());
            if let Some(view) = view {
                return view;
            }
        }
    }

    /// The text of the messages of the model's `nth` request, counted from 0.
    pub fn asked(&self, nth: usize) -> String {
        let asked = self.model.asked.lock().expect("the lock");
        let body: Value =
            serde_json::from_str(asked.get(nth).expect("the request")).expect("a request is JSON");
        body["messages"]
            .as_array()
            .expect("its messages")
            .iter()
            .map(|message| match &message["content"] {
                Value::String(text) => text.clone(),
                other => other
                    .as_array()
                    .map(|parts| {
                        parts
                            .iter()
                            .filter_map(|part| part["text"].as_str())
                            .collect::<String>()
                    })
                    .unwrap_or_default(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The port of the stand-in for the model's host.
    pub fn model_port(&self) -> u16 {
        self.model_port
    }

    /// The `Authorization` header of each request the model got, in order.
    pub fn keys(&self) -> Vec<String> {
        self.model.keys.lock().expect("the lock").clone()
    }

    /// How many times the program warmed the model (`DOOR-warm`).
    pub fn warmed(&self) -> usize {
        *self.model.warmed.lock().expect("the lock")
    }

    /// What the weave's command was handed, or none when it never ran.
    pub fn weave_heard(&self) -> Option<Value> {
        let heard = std::fs::read(self.scratch.join("weave/heard.json")).ok()?;
        serde_json::from_slice(&heard).ok()
    }

    /// A file of the working folder.
    pub fn in_the_folder(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.scratch.join("work").join(name)).ok()
    }
}
