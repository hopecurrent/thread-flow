// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The recording transport (`wire::recorded::Recording`): every request goes
//! on to the transport it wraps, and each request and its answer, whole, is
//! told to the sink (`INF-record`).

use std::sync::{Arc, Mutex};
use std::time::Duration;
use thread_flow_inference::{Recorded, Recording, Reply, Request, Wire};

/// One request, whole.
fn request() -> Request {
    Request {
        url: String::from("http://127.0.0.1:11434/v1/chat/completions"),
        headers: vec![(
            String::from("content-type"),
            String::from("application/json"),
        )],
        body: String::from(r#"{"model":"llama3","messages":[]}"#),
    }
}

/// A sink that keeps each request and its answer.
type Seen = Arc<Mutex<Vec<(Request, Result<Reply, String>)>>>;

fn sink(seen: &Seen) -> thread_flow_inference::Keep {
    let seen = Arc::clone(seen);
    Arc::new(
        move |request: &Request, reply: &Result<Reply, String>, _took: Duration| {
            seen.lock()
                .expect("the lock")
                .push((request.clone(), reply.clone()));
        },
    )
}

/// A recording over a `Recorded` transport that answers `body`, and the sink
/// it tells.
fn recording(body: &str) -> (Arc<Recorded>, Recording, Seen) {
    let inner = Arc::new(Recorded::answering(200, body));
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let wire = Recording::new(inner.clone(), sink(&seen));
    (inner, wire, seen)
}

/// A request goes on to the transport it wraps, and the sink hears the whole
/// request and its answer, once (`INF-record`).
#[test]
fn a_recording_passes_the_request_on_and_tells_the_whole_request_and_answer() {
    let (inner, wire, seen) = recording(r#"{"ok":true}"#);

    let answered =
        futures::executor::block_on(wire.post(request())).expect("the answer comes back");

    assert_eq!(answered.status, 200);
    assert_eq!(inner.sent(), vec![request()], "the request went on");
    let seen = seen.lock().expect("the lock");
    assert_eq!(seen.len(), 1, "one request, one telling");
    assert_eq!(seen[0].0, request());
    assert_eq!(
        seen[0].1.as_ref().expect("an answer").body,
        r#"{"ok":true}"#
    );
}

/// A streamed request is told to the sink too, whole, once (`INF-record`).
#[test]
fn a_streamed_recording_tells_the_request_and_answer_once() {
    let (inner, wire, seen) = recording(r#"{"ok":true}"#);

    let line = |_: &str| {};
    let _ = futures::executor::block_on(wire.post_lines(request(), &line))
        .expect("the answer comes back");

    assert_eq!(inner.sent(), vec![request()], "the request went on");
    let seen = seen.lock().expect("the lock");
    assert_eq!(seen.len(), 1, "one request, one telling");
    assert_eq!(seen[0].1.as_ref().expect("an answer").status, 200);
}
