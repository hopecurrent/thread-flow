// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The transport over the program's client (`src/inference.rs`).

use std::sync::Mutex;
use std::time::Duration;
use thread_flow_inference::profiles::OPENROUTER;
use thread_flow_inference::{Profile, Reply, Request, Wire};
use thread_flow_server::inference::Over;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A server on the loopback address that answers one request with `status`
/// and `body`, and gives back what the request held.
async fn once(status: u16, body: &'static str) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let at = listener.local_addr().expect("an address");
    let task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("a request");
        let mut buffer = vec![0_u8; 8192];
        let read = stream.read(&mut buffer).await.expect("a request");
        stream
            .write_all(
                format!(
                    "HTTP/1.1 {status} OK\r\ncontent-type: application/json\r\nretry-after: 30\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .expect("an answer");
        String::from_utf8_lossy(&buffer[..read]).into_owned()
    });
    (format!("http://{at}/chat/completions"), task)
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().build().expect("a client")
}

#[tokio::test]
async fn a_request_goes_over_the_programs_client_and_comes_back_whole() {
    let (url, server) = once(200, r#"{"choices":[]}"#).await;
    let transport = Over::new(client());
    let reply = transport
        .post(Request {
            url,
            headers: vec![(
                String::from("content-type"),
                String::from("application/json"),
            )],
            body: String::from(r#"{"model":"small"}"#),
        })
        .await
        .expect("an answer");
    let sent = server.await.expect("the server ends");
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, r#"{"choices":[]}"#);
    assert!(sent.contains("POST /chat/completions"));
    assert!(sent.contains(r#"{"model":"small"}"#));
}

#[tokio::test]
async fn the_headers_a_host_sends_come_back_with_its_answer() {
    let (url, server) = once(429, "slow down").await;
    let transport = Over::new(client());
    let reply: Reply = transport
        .post(Request {
            url,
            headers: Vec::new(),
            body: String::from("{}"),
        })
        .await
        .expect("an answer");
    server.await.expect("the server ends");
    assert_eq!(reply.status, 429);
    assert_eq!(reply.header("retry-after"), Some("30"));
}

#[tokio::test]
async fn a_host_that_cannot_be_reached_is_a_failure_with_its_address() {
    let transport = Over::new(client());
    let got = transport
        .post(Request {
            url: String::from("http://127.0.0.1:1/chat/completions"),
            headers: Vec::new(),
            body: String::from("{}"),
        })
        .await;
    let why = got.expect_err("no host there");
    assert!(why.contains("127.0.0.1:1"), "{why}");
}

#[test]
fn the_shipped_profiles_name_the_variable_their_key_comes_from() {
    let profile = Profile::from_json(OPENROUTER).expect("a profile");
    assert_eq!(profile.key_env, ["OPENROUTER_API_KEY"]);
}

/// The transport tells each line of a body as it arrives: the host sends the
/// rest only once the first line was told, so a transport that read the body
/// whole first would wait for ever (`DOOR-stream`).
#[tokio::test]
async fn each_line_of_a_body_is_told_as_it_arrives() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let at = listener.local_addr().expect("an address");
    let (first_told, first_heard) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("a request");
        let mut buffer = vec![0_u8; 8192];
        let read = stream.read(&mut buffer).await.expect("a request");
        assert!(read > 0, "the request came");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\ndata: one\n\n")
            .await
            .expect("the first line");
        stream.flush().await.expect("sent");
        first_heard
            .await
            .expect("the first line was told before the rest was sent");
        stream.write_all(b"data: two\n\n").await.expect("the rest");
    });
    let first = Mutex::new(Some(first_told));
    let lines = Mutex::new(Vec::new());
    let line = |text: &str| {
        lines.lock().expect("the lock").push(text.to_owned());
        first
            .lock()
            .expect("the lock")
            .take()
            .map(|told| told.send(()));
    };
    let transport = Over::new(client());

    let reply = tokio::time::timeout(
        Duration::from_secs(10),
        transport.post_lines(
            Request {
                url: format!("http://{at}/chat/completions"),
                headers: Vec::new(),
                body: String::from("{}"),
            },
            &line,
        ),
    )
    .await
    .expect("the body was read as it came")
    .expect("an answer");

    server.await.expect("the server ends");
    assert_eq!(
        lines.lock().expect("the lock").clone(),
        ["data: one", "", "data: two", ""]
    );
    assert_eq!(reply.body, "data: one\n\ndata: two\n\n");
}
