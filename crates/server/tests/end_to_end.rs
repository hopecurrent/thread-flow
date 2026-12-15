// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! One run end to end through the real program: the `thread-flow-hub`
//! binary, started over a recorded model on the loopback address, takes a
//! new character card over the protocol, runs its character on rig inside the
//! program, asks the person before it writes a file, and reports the card
//! done. Nothing reaches the network but the loopback address.

mod common;

#[path = "common/replay.rs"]
mod replay;

use axum::extract::State;
use common::Scratch;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOKEN: &str = "an-end-to-end-token-0123456789abcdef";

/// The program, killed when the test ends however it ends.
struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    listener.local_addr().expect("its address").port()
}

fn connect(port: u16, until: Instant) -> TcpStream {
    loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => return stream,
            Err(err) => {
                assert!(Instant::now() < until, "the program never listened: {err}");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Posts one intent and gives the answer's status.
fn post(port: u16, intent: &Value) -> u16 {
    let body = intent.to_string();
    let mut stream = connect(port, Instant::now() + Duration::from_secs(5));
    let request = format!(
        "POST /intent HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nx-token: {TOKEN}\r\n\
         x-thread-flow-screen: e2e\r\ncontent-type: application/json\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .expect("the intent is sent");
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .expect("the answer is read");
    answer
        .split_whitespace()
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or(0)
}

/// The screen's stream of views, one JSON view at a time.
struct Views(BufReader<TcpStream>);

impl Views {
    fn open(port: u16) -> Views {
        let mut stream = connect(port, Instant::now() + Duration::from_secs(20));
        let request = format!(
            "GET /views?screen=e2e HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nx-token: {TOKEN}\r\n\r\n"
        );
        stream
            .write_all(request.as_bytes())
            .expect("the stream is asked for");
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .expect("a timeout");
        Views(BufReader::new(stream))
    }

    /// The next view on the stream.
    fn next(&mut self) -> Value {
        let mut line = String::new();
        loop {
            line.clear();
            let read = self.0.read_line(&mut line).expect("the stream is read");
            assert!(read > 0, "the stream ended");
            if let Some(data) = line.trim_end().strip_prefix("data:") {
                let data = data.trim_start();
                return serde_json::from_str(data).expect("a view is JSON");
            }
        }
    }

    fn close(self) {
        drop(self.0.get_ref().shutdown(Shutdown::Both));
    }
}

/// The card's view, once one comes after `show`. An intent on a card may be
/// handled before the one that makes the card, so this asks again at each
/// change, as the screens do.
fn card(port: u16, views: &mut Views, number: u64, until: Instant) -> Value {
    let show = json!({ "kind": "show", "view": { "kind": "card", "number": number } });
    assert_eq!(post(port, &show), 202);
    loop {
        assert!(Instant::now() < until, "no view of card {number} came");
        let view = views.next();
        if view["kind"] == "card" && view["number"] == number {
            return view;
        }
        if view["kind"] == "changed" {
            assert_eq!(post(port, &show), 202);
        }
    }
}

/// A local server that answers each chat request with the next recorded
/// reply, so the binary's model reaches the loopback address and no
/// provider.
fn serve(replies: Vec<String>) -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    listener.set_nonblocking(true).expect("non-blocking");
    let queue = Arc::new(Mutex::new(replies.into_iter().collect::<VecDeque<_>>()));
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        runtime.block_on(async move {
            let app = axum::Router::new()
                .route("/v1/chat/completions", axum::routing::post(answer))
                .with_state(queue);
            let listener = tokio::net::TcpListener::from_std(listener).expect("the listener");
            axum::serve(listener, app).await.expect("the server");
        });
    });
    port
}

async fn answer(
    State(queue): State<Arc<Mutex<VecDeque<String>>>>,
) -> impl axum::response::IntoResponse {
    let reply = queue
        .lock()
        .expect("the lock")
        .pop_front()
        .unwrap_or_default();
    (
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        reply,
    )
}

/// The program listens on `127.0.0.1` at the port given, and the test reaches it there
/// (`PROG-listen`).
#[test]
fn an_character_card_runs_on_rig_through_the_program_and_is_reported_done() {
    let scratch = Scratch::new("end-to-end");
    let (data, folder) = (scratch.join("data"), scratch.join("work"));
    std::fs::create_dir_all(&folder).expect("the working folder");
    let model_port = serve(vec![
        replay::reply(
            0,
            &replay::tool(
                "write",
                json!({ "path": "practice-note.md", "content": "A note from the practice model.\n" }),
            ),
        ),
        replay::reply(
            1,
            &replay::text("I wrote practice-note.md in the working folder."),
        ),
    ]);
    let port = free_port();
    let child = Command::new(env!("CARGO_BIN_EXE_thread-flow-hub"))
        .args(["--data", &data.display().to_string()])
        .args(["--folder", &folder.display().to_string()])
        .args(["--port", &port.to_string(), "--model", "llamacpp/replay"])
        .env("THREAD_FLOW_TOKEN", TOKEN)
        .env_remove("THREAD_FLOW_MODEL")
        .env(
            "LLAMACPP_API_BASE_URL",
            format!("http://127.0.0.1:{model_port}/v1"),
        )
        .env("LLAMACPP_API_KEY", "a-replay-key")
        .args(["--log", "verbose"])
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(scratch.join("program.log")).expect("the log file"))
        .spawn()
        .expect("the program starts");
    let _program = Program(child);
    let mut views = Views::open(port);

    // The character asks before it changes a file.
    let careful = json!({
        "kind": "settings",
        "op": { "kind": "update-character", "character": {
            "id": "character",
            "name": "character",
            "provider": "llamacpp",
            "model": "replay",
            "prompt": "Do the work.",
            "tools": ["write"],
            "permissions": [
                { "action": "call-ai", "permission": "alone" },
                { "action": "write-entry", "permission": "alone" },
                { "action": "change-file", "permission": "propose" },
            ],
            "enabled": true,
        }},
    });
    assert_eq!(post(port, &careful), 202);

    let new = json!({
        "kind": "new-card",
        "what": "Write a practice note",
        "doer": "character",
        "waits_on": [],
        "request": "end-to-end-1",
    });
    assert_eq!(post(port, &new), 202);

    let until = Instant::now() + Duration::from_secs(30);
    let mut allowed = false;
    let done = loop {
        assert!(
            Instant::now() < until,
            "the card was never reported done: {}",
            std::fs::read_to_string(scratch.join("program.log")).unwrap_or_default()
        );
        let view = card(port, &mut views, 0, until);
        if view["state"] == "reported-done" {
            break view;
        }
        if let Some(asked) = view["proposals"]
            .as_array()
            .and_then(|all| all.first())
            .filter(|_| !allowed)
        {
            assert_eq!(asked["tool"], "write", "{asked}");
            assert!(
                !folder.join("practice-note.md").exists(),
                "not before a yes"
            );
            let decide = json!({
                "kind": "decide",
                "card": 0,
                "ask": asked["ask"],
                "decision": "allow",
            });
            assert_eq!(post(port, &decide), 202);
            allowed = true;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    views.close();

    assert!(
        allowed,
        "the person was asked before the character wrote the file"
    );
    assert_eq!(
        done["result"],
        "I wrote practice-note.md in the working folder."
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("practice-note.md"))
            .expect("the note is in the working folder"),
        "A note from the practice model.\n"
    );

    let session =
        std::fs::read_to_string(data.join("sessions/card-0.jsonl")).expect("the session's file");
    let entries: Vec<Value> = session
        .lines()
        .map(|line| serde_json::from_str(line).expect("an entry is JSON"))
        .collect();
    assert_eq!(entries[0]["type"], "session");
    assert_eq!(entries[0]["version"], 3);
    let roles: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry.pointer("/message/role").and_then(Value::as_str))
        .collect();
    assert_eq!(roles, ["user", "assistant", "toolResult", "assistant"]);
}
