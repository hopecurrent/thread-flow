// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The transport a model call sends through tells the program of each request
//! as it ends: its method, server, path with no query string, status, time,
//! and kind of error. A server on the loopback address stands in for a
//! provider; nothing leaves the device.

mod common;

use std::sync::{Arc, Mutex};
use thread_flow_inference::{Request, Wire};
use thread_flow_server::inference::Over;
use thread_flow_server::inner::network::Sent;

fn heard() -> (Arc<Mutex<Vec<Sent>>>, Over) {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&kept);
    let client = reqwest::Client::builder()
        .build()
        .expect("the build has an HTTP client");
    let over = Over::heard_by(
        client,
        Arc::new(move |_run: &str, sent| into.lock().expect("the lock").push(sent)),
    );
    (kept, over)
}

async fn server() -> u16 {
    let app = axum::Router::new()
        .route("/v1/fine", axum::routing::post(|| async { "{}" }))
        .route(
            "/v1/broken",
            axum::routing::post(|| async { (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "no") }),
        );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("a port");
    let port = listener.local_addr().expect("its address").port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    port
}

fn post(port: u16, path: &str) -> Request {
    Request {
        url: format!("http://127.0.0.1:{port}{path}"),
        headers: vec![(
            String::from("authorization"),
            String::from("Bearer a-secret-key"),
        )],
        body: String::from(r#"{"messages":[]}"#),
    }
}

/// No line holds a header, a query string, or a body (`LOG-network-clean`), and a line
/// that names a file names the file alone, never a secret (`LOG-secret`).
#[tokio::test]
async fn a_request_that_is_answered_is_told_with_its_status_and_no_query_string() {
    let port = server().await;
    let (kept, over) = heard();
    let answer = over.post(post(port, "/v1/fine?key=a-secret-key")).await;
    assert!(answer.is_ok());
    let kept = kept.lock().expect("the lock").clone();
    assert_eq!(kept.len(), 1);
    let sent = &kept[0];
    assert_eq!(
        (
            sent.method.as_str(),
            sent.host.as_str(),
            sent.port,
            sent.path.as_str()
        ),
        ("POST", "127.0.0.1", port, "/v1/fine")
    );
    assert_eq!((sent.status, sent.error.as_deref()), (Some(200), None));
}

#[tokio::test]
async fn a_request_the_server_failed_is_told_with_its_status() {
    let port = server().await;
    let (kept, over) = heard();
    over.post(post(port, "/v1/broken")).await.expect("a reply");
    let sent = kept.lock().expect("the lock")[0].clone();
    assert_eq!(sent.status, Some(500));
}

#[tokio::test]
async fn a_request_with_no_answer_is_told_with_a_failure_and_no_status() {
    let port = {
        let held = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        held.local_addr().expect("its address").port()
    };
    let (kept, over) = heard();
    assert!(over.post(post(port, "/v1/fine")).await.is_err());
    let sent = kept.lock().expect("the lock")[0].clone();
    assert_eq!(sent.status, None);
}
