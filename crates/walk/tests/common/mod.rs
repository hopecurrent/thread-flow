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
use std::sync::{Arc, Mutex, PoisonError};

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

/// The folder of the kept weave.
pub fn weave_folder() -> PathBuf {
    thread_flow_testkit::place::real_place(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../weaves/walk-through"),
    )
    .expect("the weave's folder")
}
