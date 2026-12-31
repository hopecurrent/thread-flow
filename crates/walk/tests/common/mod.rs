// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    dead_code,
    reason = "each test binary uses its own part of this shared module"
)]
//! What the tests of the command's process share: a stand-in for the model
//! host's wire on loopback, a scratch folder, the command run as a process,
//! and one HTTP request to a running weave. No test reaches a model.

pub mod walked;

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// A folder of the test's own, removed when the test ends. A test that
/// needs a home folder uses one of these, never the person's.
pub struct Scratch {
    root: PathBuf,
}

/// How many scratch folders this process has made, so each has its own name.
static MADE: AtomicUsize = AtomicUsize::new(0);

impl Scratch {
    /// A new, empty folder with `test` in its name.
    pub fn new(test: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!(
            "thread-flow-walk-{test}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("the scratch folder can be made");
        Scratch {
            root: thread_flow_testkit::place::real_place(&root)
                .expect("the scratch folder has a real place"),
        }
    }

    /// The folder itself, in the plain form a person types.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `text` with each `HERE` replaced by the folder joined with the
    /// rest of the path that starts there: `HERE/a/b` is the folder joined
    /// with `a` and `b`, as `Path::join` joins them on this system. A test
    /// writes a path once, with `/`, and it is the path this system writes.
    pub fn here(&self, text: &str) -> String {
        let mut parts = text.split("HERE");
        let mut written = parts.next().unwrap_or_default().to_owned();
        for after in parts {
            let end = after
                .find(|here: char| here.is_whitespace() || "\"'`,;:()[]{}<>".contains(here))
                .unwrap_or(after.len());
            let (rest, beyond) = after.split_at(end);
            written.push_str(&joined(&self.root, rest).to_string_lossy());
            written.push_str(beyond);
        }
        written
    }

    /// Writes `text` to the file `name`, a path under the folder written
    /// with `/`, making the folders above it, and answers its full path.
    pub fn file(&self, name: &str, text: &str) -> String {
        let path = joined(&self.root, name);
        std::fs::create_dir_all(path.parent().expect("a folder above")).expect("the folders");
        std::fs::write(&path, text).expect("the file can be written");
        path.to_string_lossy().into_owned()
    }

    /// Makes the folder `name`, a path under the folder written with `/`,
    /// and answers its full path.
    pub fn folder(&self, name: &str) -> String {
        let path = joined(&self.root, name);
        std::fs::create_dir_all(&path).expect("the folder can be made");
        path.to_string_lossy().into_owned()
    }
}

/// `start` joined with each part of `rest`, a path written with `/`.
pub fn joined(start: &Path, rest: &str) -> PathBuf {
    rest.split('/')
        .filter(|part| !part.is_empty())
        .fold(start.to_path_buf(), |path, part| path.join(part))
}

/// `rest`, a path under the home written with `/`, as a person is shown
/// it: `~` joined with each part, as this system joins a path (`~/a/b` on
/// Unix, `~\a\b` on Windows; `WALK-questions`).
pub fn tilde(rest: &str) -> String {
    joined(Path::new("~"), rest).display().to_string()
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.root));
    }
}

/// One HTTP message read whole from `stream`: its first line and headers,
/// and its body.
fn message(stream: &mut TcpStream) -> (String, String) {
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<usize>().ok());
            if length.is_some_and(|length| body.len() >= length) {
                return (head.to_owned(), body.to_owned());
            }
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
                return (head.to_owned(), body.to_owned());
            }
            Ok(read) => bytes.extend_from_slice(&chunk[..read]),
        }
    }
}

/// What a model host answers when the model says `content`: 230 tokens in,
/// 14 out, and no cost stated.
pub fn host_says(content: &str) -> String {
    host_says_at(content, None)
}

/// The same, with the `cost` the host states when it states one.
pub fn host_says_at(content: &str, cost: Option<f64>) -> String {
    json!({
        "choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": content}}],
        "usage": {"prompt_tokens": 230, "completion_tokens": 14, "cost": cost},
    })
    .to_string()
}

/// One whole HTTP answer of `status` and `body`.
fn answer(status: u16, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// A stand-in for the model host on loopback: it answers each request with
/// the next of its replies, the last one again after that, and keeps each
/// request it got.
pub struct Host {
    /// The address the command is pointed at.
    pub base: String,
    heard: Arc<Mutex<Vec<(String, String)>>>,
}

impl Host {
    /// A host that answers `replies` in order, each a status and a body.
    pub fn answering(replies: Vec<(u16, String)>) -> Host {
        Host::writing(
            replies
                .iter()
                .map(|(status, body)| answer(*status, body))
                .collect(),
        )
    }

    /// A host that writes `replies` in order, each as the bytes of a whole
    /// answer, and closes.
    pub fn writing(replies: Vec<String>) -> Host {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("the port").port();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let kept = heard.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let asked = message(&mut stream);
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                let reply = replies
                    .get(kept.len())
                    .or(replies.last())
                    .cloned()
                    .unwrap_or_default();
                kept.push(asked);
                drop(stream.write_all(reply.as_bytes()));
            }
        });
        Host {
            base: format!("http://127.0.0.1:{port}"),
            heard,
        }
    }

    /// Each request so far: its first line and headers, and its body.
    pub fn heard(&self) -> Vec<(String, String)> {
        self.heard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// How the command's process ended.
pub struct Ended {
    /// Its exit status.
    pub code: Option<i32>,
    /// What it printed.
    pub out: String,
    /// What it wrote to its standard error.
    pub err: String,
}

impl Ended {
    /// The record it printed.
    pub fn record(&self) -> Value {
        serde_json::from_str(&self.out).expect("the command printed a record")
    }
}

/// Runs the command with `input` on its standard input, `args`, and no
/// variable of the model's, no home, and no folders but what `env` gives.
pub fn walk(input: &str, args: &[&str], env: &[(&str, &str)]) -> Ended {
    walk_bytes(input.as_bytes(), args, env)
}

/// Runs the command as [`walk`] does, with no argument and `folder` as the
/// folder it runs in.
pub fn walk_in(folder: &Path, input: &str, env: &[(&str, &str)]) -> Ended {
    run(input.as_bytes(), &[], env, Some(folder))
}

/// Runs the command as [`walk`] does, with `input` as bytes.
pub fn walk_bytes(input: &[u8], args: &[&str], env: &[(&str, &str)]) -> Ended {
    run(input, args, env, None)
}

/// Runs the command, in `folder` when one is given.
fn run(input: &[u8], args: &[&str], env: &[(&str, &str)], folder: Option<&Path>) -> Ended {
    let mut child = Command::new(env!("CARGO_BIN_EXE_thread-flow-walk"))
        .args(args)
        .current_dir(folder.unwrap_or(Path::new(".")))
        .env_remove("OPENROUTER_API_KEY")
        .env_remove("THREAD_FLOW_WALK_BASE")
        .env_remove("THREAD_FLOW_WALK_FOLDERS")
        .env_remove("HOME")
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the command starts");
    child
        .stdin
        .take()
        .expect("its standard input")
        .write_all(input)
        .expect("the record is written");
    let output = child.wait_with_output().expect("the command ends");
    Ended {
        code: output.status.code(),
        out: String::from_utf8_lossy(&output.stdout).into_owned(),
        err: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// One request to the loopback `port`: the status and the body as JSON.
pub fn request(port: u16, method: &str, path: &str, body: Option<&Value>) -> (u16, Value) {
    let body = body.map(Value::to_string).unwrap_or_default();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("the weave answers");
    stream
        .write_all(
            format!(
                "{method} {path} HTTP/1.1\r\nhost: 127.0.0.1\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .expect("the request is written");
    let mut answer = String::new();
    drop(stream.read_to_string(&mut answer));
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or(0);
    (status, serde_json::from_str(body).unwrap_or(Value::Null))
}

/// The fixture weave the walk tests read: built once, in a folder of its
/// own, by `stol new` and the walk-through's own files, rather than read
/// from a weave laid out in the tree.
static WEAVE: OnceLock<Scratch> = OnceLock::new();

/// The folder of the fixture weave: the walk-through, built in a temporary
/// folder of the test's own.
pub fn weave_folder() -> PathBuf {
    WEAVE.get_or_init(build_weave).root().join("walk-through")
}

/// Builds the fixture weave: `stol new` writes the scaffold a weave starts
/// from, and the walk-through's own files are written over it. The same
/// scaffold is written here when no `stol` with `new` is on the path, so
/// the tests run where no stol is kept.
fn build_weave() -> Scratch {
    let scratch = Scratch::new("weave");
    if !scaffold_by_stol(scratch.root()) {
        scaffold_here(scratch.root());
    }
    // The walk-through's own files, over the scaffold.
    scratch.file("walk-through/walk-through.stol.json", WEAVE_TEXT);
    scratch.file("walk-through/walk-through.json", THREADING);
    scratch.file("walk-through/jobs/add-a-folder.json", JOB_ADD_A_FOLDER);
    scratch.file("walk-through/jobs/add-a-weave.json", JOB_ADD_A_WEAVE);
    scratch.file("walk-through/leaves/walk", LEAF);
    scratch.file("walk-through/run.sh", RUN_SH);
    // The walk-through's own files mark its two commands runnable, and
    // `stol check` refuses a leaf it cannot run.
    runnable(&joined(scratch.root(), "walk-through/leaves/walk"));
    runnable(&joined(scratch.root(), "walk-through/run.sh"));
    scratch.file(
        "walk-through/cases/answers-read-then-gathered.json",
        CASE_ANSWERS_READ_THEN_GATHERED,
    );
    scratch.file("walk-through/cases/command-fails.json", CASE_COMMAND_FAILS);
    scratch.file(
        "walk-through/cases/job-chosen-first-question.json",
        CASE_JOB_CHOSEN_FIRST_QUESTION,
    );
    scratch.file(
        "walk-through/cases/job-not-chosen-then-chosen.json",
        CASE_JOB_NOT_CHOSEN_THEN_CHOSEN,
    );
    scratch.file("walk-through/cases/person-stops.json", CASE_PERSON_STOPS);
    scratch.file(
        "walk-through/cases/refused-and-asked-again.json",
        CASE_REFUSED_AND_ASKED_AGAIN,
    );
    // The scaffold's own case is not the walk-through's: `stol test cases`
    // must find the walk-through's six and no other.
    drop(std::fs::remove_file(
        scratch
            .root()
            .join("walk-through/cases/a-record-is-taken-in.json"),
    ));
    scratch
}

/// Makes `path` a command, on unix: the walk-through's own files mark
/// `leaves/walk` and `run.sh` runnable, and a check refuses a leaf it cannot
/// run. The executable bit means nothing on Windows, so nothing is done there.
fn runnable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .expect("the command can be made runnable");
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Runs `stol new walk-through` in `root`, and says whether it wrote the
/// scaffold. The stol is the one `STOL` names, else `stol` on the path.
fn scaffold_by_stol(root: &Path) -> bool {
    let stol = std::env::var_os("STOL").unwrap_or_else(|| "stol".into());
    Command::new(stol)
        .args(["new", "walk-through"])
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Writes the scaffold `stol new` writes, for a machine that keeps no
/// stol: the folders a weave grows into, and the weave and case it starts
/// from. The walk-through's own files are written over it.
fn scaffold_here(root: &Path) {
    for folder in ["cases", "leaves", "lib", "guidelines", "prompts"] {
        std::fs::create_dir_all(root.join("walk-through").join(folder))
            .expect("the scaffold's folders can be made");
    }
    std::fs::write(
        root.join("walk-through/walk-through.stol.json"),
        SCAFFOLD_WEAVE,
    )
    .expect("the scaffold's weave can be written");
    std::fs::write(
        root.join("walk-through/cases/a-record-is-taken-in.json"),
        SCAFFOLD_CASE,
    )
    .expect("the scaffold's case can be written");
}

/// The weave `stol new` writes: one state and one way out, a record posted
/// to it going from `new` to `done`.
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

/// `walk-through.stol.json`.
const WEAVE_TEXT: &str = r#"{
  "weavecode": 0.1,
  "why": "A person is asked, one plain question at a time, for the few facts a job needs; a small model chooses the job and reads each answer, and code checks what it gives. The person may stop.",
  "start": "reading",
  "state": {
    "reading": {
      "why": "The command has the model choose the record's job when it names none and read what the person typed, checks what the model gave, and writes the next question, or says the facts are complete or the person stopped.",
      "take": "walk",
      "move": [
        { "completed": "deciding" },
        { "failed": "broken" }
      ]
    },
    "deciding": {
      "why": "A record with every fact goes on, one the person stopped ends; any other goes to the person.",
      "move": [
        { "when": { "eq": ["complete", true] }, "go": "gathered" },
        { "when": { "eq": ["stopped", true] }, "go": "stopped" },
        { "otherwise": "asking" }
      ]
    },
    "asking": {
      "why": "Answer the question this record holds. When the last answer was not taken, said tells why.",
      "rests": "returned",
      "move": [
        { "when": { "eq": ["answered", true] }, "go": "reading" }
      ]
    },
    "gathered": {
      "why": "Every fact the job needs is in the record under have, each checked; whoever sent the record does the job.",
      "rests": "finished"
    },
    "stopped": {
      "why": "The person stopped, or the same thing was asked as often as it may be. The record is not complete, and nothing is to be done with what have holds.",
      "rests": "finished"
    },
    "broken": {
      "why": "The command could not run, so nothing was asked or read.",
      "rests": "failed"
    }
  }
}
"#;

/// `walk-through.json`.
const THREADING: &str = r#"{
  "weave": "walk-through.stol.json",
  "port": 4517
}
"#;

/// `jobs/add-a-folder.json`.
const JOB_ADD_A_FOLDER: &str = r#"{
  "for": "Add a folder Thread Flow works in.",
  "wanted": [
    {
      "name": "path",
      "question": "Which folder? For example ~/work.",
      "description": "The folder Thread Flow works in.",
      "example": "~/work",
      "form": "folder"
    },
    {
      "name": "name",
      "question": "What do you want to call the folder at {path}?",
      "description": "What to call the folder in Thread Flow.",
      "example": "Work",
      "form": "text"
    }
  ]
}
"#;

/// `jobs/add-a-weave.json`.
const JOB_ADD_A_WEAVE: &str = r#"{
  "for": "Add a weave Thread Flow runs.",
  "wanted": [
    {
      "name": "file",
      "question": "Which file holds the weave? For example ~/work/tiny.stol.json.",
      "description": "The file that holds the weave.",
      "example": "~/work/tiny.stol.json",
      "form": "file",
      "suffix": ".stol.json"
    },
    {
      "name": "name",
      "question": "What do you want to call the weave at {file}?",
      "description": "What to call the weave in Thread Flow.",
      "example": "Tiny",
      "form": "text"
    }
  ]
}
"#;

/// `leaves/walk`.
const LEAF: &str = r#"#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Proprietary
#
# The walk-through weave's one command, `walk`: a running weave finds this
# file by its name in the `leaves` folder beside the weave, hands it the
# record on standard input, and takes what it prints as the new record
# (specs/12-walk-through.md, WALK-command).
#
# It runs the built `thread-flow-walk`, or the program THREAD_FLOW_WALK
# names, with the folder of jobs a record that names no facts is walked
# through one of: jobs/, or the folder THREAD_FLOW_WALK_JOBS names.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
walk=${THREAD_FLOW_WALK:-$here/../../../target/debug/thread-flow-walk}
if [ ! -x "$walk" ]; then
  echo "walk: $walk is not built: run the weave's run.sh" >&2
  exit 127
fi
exec "$walk" "${THREAD_FLOW_WALK_JOBS:-$here/../jobs}"
"#;

/// `run.sh`.
const RUN_SH: &str = r#"#!/bin/sh
# SPDX-License-Identifier: LicenseRef-Proprietary
#
# Runs the walk-through weave on this device, in the foreground, at the port
# walk-through.json names: builds the weave's one command, fetches the
# pinned `stol` when it is not here, and starts it with the threading
# (specs/12-walk-through.md, WALK-threading). The model's key is read from
# OPENROUTER_API_KEY when the model reads a statement or an answer.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../.."
cargo build -p thread-flow-walk
stol=$(cargo xtask stol | tail -n 1)
exec "$stol" --host "$here/walk-through.json"
"#;

/// `cases/answers-read-then-gathered.json`.
const CASE_ANSWERS_READ_THEN_GATHERED: &str = r#"{ "weave": "../walk-through.stol.json",
  "why": "The model reads each answer, one call each and one more to pick among the files where the person said it is, code checks what it gave, and the record is gathered with every fact. A case cannot patch, so the command's answer sets answered as the person's patch would.",
  "post": [ {"id": "r", "walk": {"wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}]}} ],
  "answers": { "walk": { "r": [
    {"set": {"complete": false, "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "have": {}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 0, "tokens_in": 0, "tokens_out": 0, "dollars": 0.0}, "walk": {"wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "file"}, "answered": true, "answer": "the tiny one on my desktop"}},
    {"set": {"complete": false, "question": "What do you want to call the weave at ~/Desktop/tiny.stol.json?", "have": {"file": "/people/a/Desktop/tiny.stol.json"}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 2, "tokens_in": 460, "tokens_out": 28, "dollars": 0.000037152}, "walk": {"wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "name", "looked": {"file": "desktop"}}, "answered": true, "answer": "call it Tiny"}},
    {"set": {"complete": true, "answered": false, "answer": null, "question": null, "have": {"file": "/people/a/Desktop/tiny.stol.json", "name": "Tiny"}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 3, "tokens_in": 690, "tokens_out": 42, "dollars": 0.000055728}, "walk": {"wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}]}}} ] } },
  "expect": { "r": {"trace": ["reading", "deciding", "asking", "reading", "deciding", "asking", "reading", "deciding", "gathered"], "rests": "finished", "record": {"complete": true, "have": {"file": "/people/a/Desktop/tiny.stol.json", "name": "Tiny"}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 3, "tokens_in": 690, "tokens_out": 42, "dollars": 0.000055728}}} } }
"#;

/// `cases/command-fails.json`.
const CASE_COMMAND_FAILS: &str = r#"{ "weave": "../walk-through.stol.json",
  "why": "A command that cannot run, as with no key when the model is needed, leaves the record broken.",
  "post": [ {"id": "r", "statement": "add a weave"} ],
  "answers": { "walk": { "r": [
    {"exit": 1, "stderr": "walk: no key for the model: OPENROUTER_API_KEY is not set, and reading an answer needs the model"} ] } },
  "expect": { "r": {"trace": ["reading", "broken"], "rests": "failed"} } }
"#;

/// `cases/job-chosen-first-question.json`.
const CASE_JOB_CHOSEN_FIRST_QUESTION: &str = r#"{ "weave": "../walk-through.stol.json",
  "why": "A record a card sent holds only the statement: the model chooses its job and reads the same words for the job's facts, and only what is still missing is asked.",
  "post": [ {"id": "r", "statement": "add the tiny weave on my desktop"} ],
  "answers": { "walk": { "r": [
    {"set": {"complete": false, "answered": false, "question": "What do you want to call the weave at ~/Desktop/tiny.stol.json?", "have": {"file": "/people/a/Desktop/tiny.stol.json"}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 2, "tokens_in": 460, "tokens_out": 28, "dollars": 0.000037152}, "walk": {"job": "add-a-weave", "wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "name", "looked": {"file": "desktop"}}}} ] } },
  "expect": { "r": {"trace": ["reading", "deciding", "asking"], "rests": "returned", "record": {"complete": false, "question": "What do you want to call the weave at ~/Desktop/tiny.stol.json?", "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 2, "tokens_in": 460, "tokens_out": 28, "dollars": 0.000037152}, "walk": {"job": "add-a-weave", "wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "name", "looked": {"file": "desktop"}}}} } }
"#;

/// `cases/job-not-chosen-then-chosen.json`.
const CASE_JOB_NOT_CHOSEN_THEN_CHOSEN: &str = r#"{ "weave": "../walk-through.stol.json",
  "why": "A statement that settles no job makes the record ask the person which they mean; their answer is read the same way, the job is chosen, and the first question is asked. A case cannot patch, so the command's answer sets answered as the person's patch would.",
  "post": [ {"id": "r", "statement": "help me set something up"} ],
  "answers": { "walk": { "r": [
    {"set": {"complete": false, "question": "Which of these do you want? 1. Add a folder Thread Flow works in. 2. Add a weave Thread Flow runs.", "said": "Which do you want to add: a folder or a weave?", "have": {}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 1, "tokens_in": 230, "tokens_out": 14, "dollars": 0.000018576}, "walk": {}, "answered": true, "answer": "the second one"}},
    {"set": {"complete": false, "answered": false, "answer": null, "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "said": null, "have": {}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 2, "tokens_in": 460, "tokens_out": 28, "dollars": 0.000037152}, "walk": {"job": "add-a-weave", "wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "file"}}} ] } },
  "expect": { "r": {"trace": ["reading", "deciding", "asking", "reading", "deciding", "asking"], "rests": "returned", "record": {"question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 2, "tokens_in": 460, "tokens_out": 28, "dollars": 0.000037152}, "walk": {"job": "add-a-weave", "wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "file"}}} } }
"#;

/// `cases/person-stops.json`.
const CASE_PERSON_STOPS: &str = r#"{ "weave": "../walk-through.stol.json",
  "why": "A person who says they want to stop ends the walk: the record rests finished in stopped, not complete, with what was given before, and nothing is asked again. A case cannot patch, so the command's answer sets answered as the person's patch would.",
  "post": [ {"id": "r", "statement": "add the tiny weave on my desktop"} ],
  "answers": { "walk": { "r": [
    {"set": {"complete": false, "question": "What do you want to call the weave at ~/Desktop/tiny.stol.json?", "have": {"file": "/people/a/Desktop/tiny.stol.json"}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 2, "tokens_in": 460, "tokens_out": 28, "dollars": 0.000037152}, "walk": {"job": "add-a-weave", "wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "name", "looked": {"file": "desktop"}}, "answered": true, "answer": "never mind, leave it"}},
    {"set": {"complete": false, "stopped": true, "answered": false, "answer": null, "question": null, "said": "You stopped this. Nothing was done with what you gave.", "have": {"file": "/people/a/Desktop/tiny.stol.json"}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 3, "tokens_in": 690, "tokens_out": 42, "dollars": 0.000055728}, "walk": {"job": "add-a-weave", "wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}]}}} ] } },
  "expect": { "r": {"trace": ["reading", "deciding", "asking", "reading", "deciding", "stopped"], "rests": "finished", "record": {"complete": false, "stopped": true, "said": "You stopped this. Nothing was done with what you gave.", "have": {"file": "/people/a/Desktop/tiny.stol.json"}}} } }
"#;

/// `cases/refused-and-asked-again.json`.
const CASE_REFUSED_AND_ASKED_AGAIN: &str = r#"{ "weave": "../walk-through.stol.json",
  "why": "An answer that gives no fact that passes the check is not taken: the person is asked again with more help, and said tells why.",
  "post": [ {"id": "r", "walk": {"wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}]}} ],
  "answers": { "walk": { "r": [
    {"set": {"complete": false, "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "have": {}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 0, "tokens_in": 0, "tokens_out": 0, "dollars": 0.0}, "walk": {"wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "file"}, "answered": true, "answer": "the tiny one on my desktop"}},
    {"set": {"complete": false, "answered": false, "answer": null, "question": "I found no file ending in .stol.json on your desktop. Give its path, for example ~/work/tiny.stol.json, or say where it is: on your desktop, in your documents or in your downloads. Not sure where? Say so.", "said": "That did not give the file.", "have": {}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 1, "tokens_in": 230, "tokens_out": 14, "dollars": 0.000018576}, "walk": {"wanted": [{"name": "file", "question": "Which file holds the weave? For example ~/work/tiny.stol.json.", "description": "The file that holds the weave.", "example": "~/work/tiny.stol.json", "form": "file", "suffix": ".stol.json"}, {"name": "name", "question": "What do you want to call the weave at {file}?", "description": "What to call the weave in Thread Flow.", "example": "Tiny", "form": "text"}], "asked": "file", "misses": 1, "looked": {"file": "desktop"}, "heard": "the tiny one on my desktop"}}} ] } },
  "expect": { "r": {"trace": ["reading", "deciding", "asking", "reading", "deciding", "asking"], "rests": "returned", "record": {"question": "I found no file ending in .stol.json on your desktop. Give its path, for example ~/work/tiny.stol.json, or say where it is: on your desktop, in your documents or in your downloads. Not sure where? Say so.", "said": "That did not give the file.", "have": {}, "cost": {"model": "deepseek/deepseek-v4-flash", "calls": 1, "tokens_in": 230, "tokens_out": 14, "dollars": 0.000018576}}} } }
"#;
