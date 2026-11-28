// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The transport over the program's client (`src/inference.rs`), and the keys
//! a profile names.

use rstest::rstest;
use thread_flow_inference::profiles::OPENROUTER;
use thread_flow_inference::{Profile, Reply, Request, Wire};
use thread_flow_server::inference::{Over, keys};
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

#[rstest]
#[case(&["OPENROUTER_API_KEY"], &[("OPENROUTER_API_KEY", "sk-one")], Some("sk-one"))]
#[case(&["OPENROUTER_API_KEY"], &[], None)]
#[case(&["FIRST_KEY", "SECOND_KEY"], &[("SECOND_KEY", "sk-two")], Some("sk-two"))]
#[case(&["FIRST_KEY", "SECOND_KEY"], &[("FIRST_KEY", "sk-first"), ("SECOND_KEY", "sk-second")], Some("sk-first"))]
fn a_profiles_key_comes_from_the_first_variable_it_names(
    #[case] names: &[&str],
    #[case] env: &[(&str, &str)],
    #[case] want: Option<&str>,
) {
    let profile = Profile {
        name: String::from("test"),
        base_url: String::from("http://127.0.0.1:1"),
        api: thread_flow_inference::Api::ChatCompletions,
        models: Vec::new(),
        key_env: names.iter().map(|name| (*name).to_owned()).collect(),
        base_env: Vec::new(),
        quirks: thread_flow_inference::Quirks::default(),
    };
    let got = keys(&[profile], &|name| {
        env.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    });
    assert_eq!(got.get("test").map(String::as_str), want);
}

#[test]
fn the_shipped_profiles_name_the_variable_their_key_comes_from() {
    let profile = Profile::from_json(OPENROUTER).expect("a profile");
    assert_eq!(profile.key_env, ["OPENROUTER_API_KEY"]);
}
