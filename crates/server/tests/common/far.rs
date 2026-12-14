// SPDX-License-Identifier: LicenseRef-Proprietary
//! The stand-in for a running weave: the testkit's fake behind HTTP, on the
//! loopback address. It answers the six requests in the shapes and with the
//! statuses a running weave uses (`specs/11-weaves.md`, `WEAVE-adapter`).
//! The adapter's tests and the composition root's test share it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use serde_json::{Value, json};
use thread_flow_ports::weave::{
    ANSWER_BYTES, Fields, Post, Reason, Record, Running, Weave, WeaveError,
};
use thread_flow_server::weave::IDEMPOTENCY_KEY;
use thread_flow_testkit::weave::FakeWeave;
use thread_flow_testkit::weave_contract::WRITTEN;

/// The variable the stand-in's token is in, and the token.
pub const VARIABLE: &str = "WEAVE_TOKEN";
pub const TOKEN: &str = "the-stand-ins-token";

/// One request the stand-in got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub method: String,
    /// The path and the query, as they were sent.
    pub target: String,
    pub authorization: Option<String>,
    pub key: Option<String>,
}

/// An answer the stand-in gives to every request, whatever it asks.
#[derive(Clone)]
pub enum Canned {
    /// This status and this body, with its length said.
    Whole(u16, Vec<u8>),
    /// 200 and this body in pieces, with no length said.
    Streamed(Vec<u8>),
    /// 200 and a body that is cut off before it is whole.
    Broken,
    /// A redirect to this address.
    Redirect(String),
}

/// The stand-in for a running weave: the fake behind HTTP.
pub struct Far {
    /// Whether it refuses a request that carries no token, as a running
    /// weave with a token does. `GET /health` asks none either way.
    pub asks_token: bool,
    pub fake: FakeWeave,
    pub trouble: Mutex<Option<Reason>>,
    pub canned: Mutex<Option<Canned>>,
    pub seen: Mutex<Vec<Seen>>,
}

pub fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn answer(status: u16, kind: &str, body: impl Into<Body>) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).expect("a status"))
        .header(header::CONTENT_TYPE, kind)
        .body(body.into())
        .expect("a response")
}

pub fn in_json(status: u16, body: &Value) -> Response {
    answer(status, "application/json", body.to_string())
}

/// A refusal as a running weave words one: a JSON error body.
pub fn refusal(status: u16, why: &str) -> Response {
    in_json(status, &json!({ "error": why }))
}

/// The fake's error as the status a running weave gives it.
pub fn refused(error: &WeaveError) -> Response {
    let status = match error.reason() {
        Reason::NotHeld => 404,
        Reason::NoSuchState => 422,
        Reason::Busy => 409,
        Reason::TooLarge => 413,
        _ => 400,
    };
    refusal(status, error.text())
}

/// A record as `GET /records` writes it; with its log, as `GET
/// /records/{id}` and a patch write it.
pub fn written(record: &Record, log: bool) -> Value {
    let mut said = json!({
        "id": record.id,
        "state": record.state,
        "since": humantime::format_rfc3339_millis(record.since).to_string(),
        "record": record.fields,
    });
    if log {
        said["log"] =
            json!([{ "at": "2026-12-10T09:30:00.000Z", "to": record.state, "reason": "Placed" }]);
    }
    said
}

/// What an `Idempotency-Key` header holds between its quotes.
pub fn unquoted(header: &str) -> Option<String> {
    let inner = header.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\\\"", "\"").replace("\\\\", "\\"))
}

impl Canned {
    pub fn response(&self) -> Response {
        let pieces = |body: &[u8]| -> Vec<std::io::Result<Vec<u8>>> {
            body.chunks(65_536)
                .map(|piece| Ok(piece.to_vec()))
                .collect()
        };
        match self {
            Canned::Whole(status, body) => answer(*status, "application/json", body.clone()),
            Canned::Streamed(body) => answer(
                200,
                "application/json",
                Body::from_stream(futures::stream::iter(pieces(body))),
            ),
            Canned::Broken => answer(
                200,
                "application/json",
                Body::from_stream(futures::StreamExt::chain(
                    futures::stream::iter([Ok(b"{\"id\"".to_vec())]),
                    futures::stream::once(async {
                        // After the head and the first piece have gone out.
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        Err(std::io::Error::other("cut"))
                    }),
                )),
            ),
            Canned::Redirect(to) => Response::builder()
                .status(StatusCode::TEMPORARY_REDIRECT)
                .header(header::LOCATION, to)
                .body(Body::empty())
                .expect("a response"),
        }
    }
}

impl Far {
    /// Starts a stand-in on `runtime`, on a loopback port of its own, and
    /// gives it with its address. It stops when the runtime does.
    pub fn stand(runtime: &tokio::runtime::Runtime, asks_token: bool) -> (Arc<Far>, String) {
        let far = Arc::new(Far {
            asks_token,
            fake: FakeWeave::following(WRITTEN),
            trouble: Mutex::new(None),
            canned: Mutex::new(None),
            seen: Mutex::new(Vec::new()),
        });
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("its address"));
        listener.set_nonblocking(true).expect("non-blocking");
        let app = axum::Router::new()
            .fallback(handle)
            .with_state(Arc::clone(&far));
        drop(runtime.spawn(async move {
            let listener = tokio::net::TcpListener::from_std(listener).expect("the listener");
            axum::serve(listener, app).await.expect("the stand-in");
        }));
        (far, address)
    }

    pub fn answer(&self, seen: &Seen, body: &[u8]) -> Response {
        if let Some(canned) = locked(&self.canned).as_ref() {
            return canned.response();
        }
        let tokenless = seen.method == "GET" && seen.target == "/health";
        let allowed =
            !self.asks_token || seen.authorization.as_deref() == Some(&format!("Bearer {TOKEN}"));
        let trouble = *locked(&self.trouble);
        match trouble {
            _ if !tokenless && !allowed => answer(401, "text/plain", ""),
            Some(Reason::Unauthorized) if !tokenless => answer(401, "text/plain", ""),
            Some(Reason::NotHeld) => refusal(404, "no record is held under that id"),
            Some(Reason::NoSuchState) => refusal(422, "the weave has no such state"),
            Some(Reason::Busy) => refusal(409, "the command of the state is running"),
            Some(Reason::Refused) => answer(
                400,
                "text/plain; charset=utf-8",
                "Failed to parse the request body as JSON:\nline 1",
            ),
            Some(Reason::TooLarge) => answer(200, "application/json", vec![b' '; ANSWER_BYTES + 1]),
            Some(Reason::Unreadable) => answer(200, "application/json", "not what was asked"),
            _ => self.natural(seen, body),
        }
    }

    /// What a running weave answers, with no trouble. The stand-in reads a
    /// path and a query as they were sent, with no escape read.
    fn natural(&self, seen: &Seen, body: &[u8]) -> Response {
        let at = Running::at("http://far.invalid", None);
        let (path, query) = seen
            .target
            .split_once('?')
            .map_or((seen.target.as_str(), None), |(path, query)| {
                (path, Some(query))
            });
        let state = query.and_then(|query| query.strip_prefix("state="));
        let id = path.strip_prefix("/records/");
        let fields = || serde_json::from_slice::<Fields>(body).expect("a JSON object");
        match (seen.method.as_str(), path, id) {
            ("GET", "/health", _) => {
                let health = self.fake.health(&at).expect("the fake's health");
                answer(
                    200,
                    "application/health+json",
                    json!({
                        "status": "pass",
                        "releaseId": health.build,
                        "version": 0.1,
                        "weave": { "name": health.name, "sha256": health.sha256 },
                    })
                    .to_string(),
                )
            }
            ("GET", "/weave", _) => answer(200, "application/json", WRITTEN),
            ("POST", "/records", _) => {
                let key = seen.key.as_deref().and_then(unquoted).expect("a key");
                let post = Post {
                    record: fields(),
                    key,
                    state: state.map(str::to_owned),
                };
                match self.fake.post(&at, &post) {
                    Ok(id) => in_json(201, &json!({ "id": id })),
                    Err(error) => refused(&error),
                }
            }
            ("GET", "/records", _) => match state.filter(|state| ["alpha", "beta"].contains(state))
            {
                Some(state) => in_json(
                    200,
                    &self
                        .fake
                        .held()
                        .iter()
                        .filter(|record| record.state == state)
                        .map(|record| written(record, false))
                        .collect(),
                ),
                None => refusal(422, "the weave has no such state"),
            },
            ("GET", _, Some(id)) => match self.fake.held().iter().find(|record| record.id == id) {
                Some(record) => in_json(200, &written(record, true)),
                None => refusal(404, "no record is held under that id"),
            },
            ("PATCH", _, Some(id)) => match self.fake.patch(&at, id, &fields()) {
                Ok(record) => in_json(200, &written(&record, true)),
                Err(error) => refused(&error),
            },
            _ => answer(404, "text/plain", ""),
        }
    }
}

pub async fn handle(State(far): State<Arc<Far>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let body = axum::body::to_bytes(body, usize::MAX)
        .await
        .expect("the request's body");
    let said = |name: &str| {
        parts
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let seen = Seen {
        method: parts.method.to_string(),
        target: parts
            .uri
            .path_and_query()
            .map(ToString::to_string)
            .unwrap_or_default(),
        authorization: said("authorization"),
        key: said(IDEMPOTENCY_KEY),
    };
    locked(&far.seen).push(seen.clone());
    let stalls = *locked(&far.trouble) == Some(Reason::TimedOut);
    if stalls {
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    far.answer(&seen, &body)
}
