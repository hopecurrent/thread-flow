// SPDX-License-Identifier: LicenseRef-Proprietary
//! The protocol over HTTP on the loopback address: a screen posts an intent
//! and is answered at once; views come later, on a stream of server-sent
//! events (the spec's `protocol-asynchronous-messages`). The same listener
//! serves the built screens, so a browser needs nothing else.
//!
//! Every name, path and port the two sides share is in this file.

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::header::{self, HeaderValue};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, get_service, post};
use serde::Deserialize;
use serde_json::json;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use thread_flow_core::protocol::{Intent, LIMITS, View, parse_intent};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};
use tower_http::services::ServeDir;

/// Where a screen posts an intent.
pub const INTENT_PATH: &str = "/intent";

/// Where a screen listens for views.
pub const VIEWS_PATH: &str = "/views";

/// The header that names the screen an intent came from, so its answer goes
/// to that screen alone. It is an address, not a secret.
pub const SCREEN_HEADER: &str = "x-thread-flow-screen";

/// Where a screen shows its token once and gets its session.
pub const SESSION_PATH: &str = "/session";

/// The header that carries the protocol's token (the spec's
/// `http-capability-in-fragment-or-header`).
pub const TOKEN_HEADER: &str = "x-token";

/// The cookie that carries a screen's session after it showed the token.
/// A page's script cannot read it, and a page from another site never
/// sends it.
pub const SESSION_COOKIE: &str = "thread-flow";

/// The fewest bytes a token may have.
pub const TOKEN_BYTES_LEAST: usize = 32;

/// The most screens listening at once (the spec's
/// `runtime-bounded-resources`).
pub const STREAMS_MOST: usize = 8;

/// The views kept for a screen that reads slowly; one that falls further
/// behind loses its stream and asks again when it reconnects.
pub const VIEWS_KEPT: usize = 256;

/// The longest name a screen may give itself, in bytes.
pub const SCREEN_NAME_BYTES: usize = 64;

/// The origins a screen may be served from besides the core itself: the
/// shell's web view. A developer's server is added by name, when the program
/// is started for one, and never otherwise.
pub const SCREEN_ORIGINS: [&str; 2] = ["tauri://localhost", "http://tauri.localhost"];

/// What the screens' pages may load and reach: themselves only.
pub const CONTENT_SECURITY_POLICY: &str =
    "default-src 'self'; connect-src 'self'; frame-ancestors 'none'";

/// One view on its way up, with the screen it answers; none when it is for
/// every screen.
#[derive(Clone, Debug)]
pub struct Sent {
    /// The screen it answers.
    pub screen: Option<String>,
    /// The view, as JSON.
    pub view: Arc<str>,
}

/// What the protocol saw, for the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// A screen opened its stream of views.
    Opened {
        /// The name the screen gave itself.
        screen: Option<String>,
        /// The streams open now, this one counted.
        open: usize,
    },
    /// A screen's stream closed.
    Closed {
        /// The name the screen gave itself.
        screen: Option<String>,
        /// The streams still open.
        open: usize,
    },
    /// A screen was refused a stream: too many are open.
    Full,
    /// The listener answered one request. A stream's answer is its first
    /// byte, not its end.
    Served {
        /// The request's method.
        method: String,
        /// The request's path, with no query string.
        path: String,
        /// The answer's status.
        status: u16,
        /// The time the answer took, in milliseconds.
        ms: u64,
    },
}

/// Takes what the protocol saw.
pub type Watch = Arc<dyn Fn(Seen) + Send + Sync>;

/// What the listener needs: where intents go, where views come from, and
/// which addresses are its own.
#[derive(Clone)]
pub struct Protocol {
    /// Hands one intent to the core, with the screen that sent it. False
    /// when the core is no longer there.
    pub intents: Arc<dyn Fn(Intent, Option<String>) -> bool + Send + Sync>,
    /// The views going up.
    pub views: broadcast::Sender<Sent>,
    /// The listener's own port.
    pub port: u16,
    origins: Vec<String>,
    token: Option<Arc<str>>,
    streams: Arc<AtomicUsize>,
    watch: Watch,
}

impl Protocol {
    /// A protocol on `port`.
    #[must_use]
    pub fn new(
        intents: Arc<dyn Fn(Intent, Option<String>) -> bool + Send + Sync>,
        views: broadcast::Sender<Sent>,
        port: u16,
    ) -> Protocol {
        Protocol {
            intents,
            views,
            port,
            origins: SCREEN_ORIGINS
                .iter()
                .map(|&origin| origin.to_owned())
                .collect(),
            token: None,
            streams: Arc::new(AtomicUsize::new(0)),
            watch: Arc::new(|_| {}),
        }
    }

    /// The same protocol, telling `watch` what it sees.
    #[must_use]
    pub fn watched(mut self, watch: Watch) -> Protocol {
        self.watch = watch;
        self
    }

    /// The same protocol behind a door: an intent or a stream is taken only
    /// from a screen that shows `token`, in the token header or in the
    /// session cookie it got for showing it once.
    #[must_use]
    pub fn locked(mut self, token: &str) -> Protocol {
        self.token = Some(token.into());
        self
    }

    /// Whether a request may use the protocol: always when there is no
    /// door, else when it carries the token.
    fn admits(&self, headers: &HeaderMap) -> bool {
        let Some(token) = &self.token else {
            return true;
        };
        let shown = headers
            .get(TOKEN_HEADER)
            .and_then(|value| value.to_str().ok());
        let kept = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|cookies| cookies.split(';'))
            .filter_map(|cookie| cookie.trim().split_once('='))
            .find(|(name, _)| *name == SESSION_COOKIE)
            .map(|(_, value)| value);
        shown.is_some_and(|shown| same(shown, token)) || kept.is_some_and(|kept| same(kept, token))
    }

    /// The same protocol, taking screens served from `origin` as well.
    #[must_use]
    pub fn allowing(mut self, origin: &str) -> Protocol {
        self.origins.push(origin.to_owned());
        self
    }

    fn is_own_host(&self, host: &str) -> bool {
        host == format!("127.0.0.1:{}", self.port) || host == format!("localhost:{}", self.port)
    }

    fn is_own_origin(&self, origin: &str) -> bool {
        origin
            .strip_prefix("http://")
            .is_some_and(|host| self.is_own_host(host))
    }
}

/// A view as the stream's JSON, for [`Sent`].
#[must_use]
pub fn as_json(view: &View) -> Arc<str> {
    // A view is plain data, so it always serialises; the fallback keeps the
    // stream's shape if that ever stops being true.
    serde_json::to_string(view)
        .unwrap_or_else(|_| String::from("{\"kind\":\"changed\"}"))
        .into()
}

/// Compares two secrets in a time that does not depend on where they
/// differ.
fn same(left: &str, right: &str) -> bool {
    left.len() == right.len()
        && left
            .bytes()
            .zip(right.bytes())
            .fold(0, |differ, (a, b)| differ | (a ^ b))
            == 0
}

fn locked_out() -> Response {
    error(
        StatusCode::UNAUTHORIZED,
        "this screen has not shown the token",
    )
}

/// A screen shows the token once, in the token header, and gets a session
/// cookie that its later requests and its stream carry by themselves. A
/// screen that already holds the cookie is answered the same way.
async fn session(State(protocol): State<Protocol>, headers: HeaderMap) -> Response {
    if !protocol.admits(&headers) {
        return locked_out();
    }
    let mut made = StatusCode::NO_CONTENT.into_response();
    if let Some(token) = &protocol.token {
        let cookie = format!("{SESSION_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/");
        if let Ok(cookie) = HeaderValue::from_str(&cookie) {
            made.headers_mut().insert(header::SET_COOKIE, cookie);
        }
    }
    made
}

/// The spec's one error shape for an HTTP answer.
fn error(status: StatusCode, text: &str) -> Response {
    (status, axum::Json(json!({ "error": text }))).into_response()
}

/// The name a screen gave itself, when it fits: 1 to [`SCREEN_NAME_BYTES`]
/// bytes of ASCII. A name that does not fit counts as none.
#[must_use]
pub fn screen_name(text: Option<&str>) -> Option<String> {
    text.filter(|name| !name.is_empty() && name.len() <= SCREEN_NAME_BYTES && name.is_ascii())
        .map(str::to_owned)
}

/// Refuses a request that did not come to this listener's own address, or
/// that a page from somewhere else sent: a page on the web cannot reach the
/// person's cards by naming the loopback address. Allowed origins get the
/// headers a browser asks for.
async fn guard(State(protocol): State<Protocol>, request: Request, next: Next) -> Response {
    let started = std::time::Instant::now();
    let method = request.method().as_str().to_owned();
    // The path alone: a query string never reaches the log.
    let path = request.uri().path().to_owned();
    let headers = request.headers();
    let text = |name| {
        headers
            .get(name)
            .and_then(|value: &HeaderValue| value.to_str().ok())
    };
    let own_host = text(header::HOST).is_some_and(|host| protocol.is_own_host(host));
    let origin = text(header::ORIGIN).map(str::to_owned);
    let allowed = origin.as_deref().filter(|o| {
        protocol.is_own_origin(o) || protocol.origins.iter().any(|allowed| allowed == o)
    });
    let allowed = allowed.and_then(|origin| HeaderValue::from_str(origin).ok());
    let mut response = if !own_host {
        error(StatusCode::FORBIDDEN, "not this program's address")
    } else if origin.is_some() && allowed.is_none() {
        error(StatusCode::FORBIDDEN, "not a screen of this program")
    } else if request.method() == Method::OPTIONS {
        let mut preflight = StatusCode::NO_CONTENT.into_response();
        let headers = preflight.headers_mut();
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, HEAD, POST"),
        );
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("content-type, x-thread-flow-screen, x-token"),
        );
        headers.insert(
            header::ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static("600"),
        );
        preflight
    } else {
        next.run(request).await
    };
    let headers = response.headers_mut();
    if let Some(origin) = allowed.filter(|_| own_host) {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        headers.insert(header::VARY, HeaderValue::from_static("origin"));
    }
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    (protocol.watch)(Seen::Served {
        method,
        path,
        status: response.status().as_u16(),
        ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    });
    response
}

async fn intent(
    State(protocol): State<Protocol>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    if !protocol.admits(&headers) {
        return locked_out();
    }
    let Ok(body) = body else {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "the intent is too large");
    };
    let intent = match parse_intent(&body) {
        Ok(intent) => intent,
        Err(failed) => return error(StatusCode::BAD_REQUEST, &failed.text),
    };
    let screen = screen_name(
        headers
            .get(SCREEN_HEADER)
            .and_then(|value| value.to_str().ok()),
    );
    if (protocol.intents)(intent, screen) {
        (StatusCode::ACCEPTED, axum::Json(json!({}))).into_response()
    } else {
        let mut gone = error(StatusCode::SERVICE_UNAVAILABLE, "the core is stopping");
        gone.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
        gone
    }
}

#[derive(Deserialize)]
struct Listener {
    screen: Option<String>,
}

/// Counts one open stream until it is dropped, and tells the watch when
/// it closes.
struct Open {
    streams: Arc<AtomicUsize>,
    screen: Option<String>,
    watch: Watch,
}

impl Drop for Open {
    fn drop(&mut self) {
        let open = self
            .streams
            .fetch_sub(1, Ordering::SeqCst)
            .saturating_sub(1);
        (self.watch)(Seen::Closed {
            screen: self.screen.take(),
            open,
        });
    }
}

async fn views(
    State(protocol): State<Protocol>,
    headers: HeaderMap,
    Query(listener): Query<Listener>,
) -> Response {
    if !protocol.admits(&headers) {
        return locked_out();
    }
    let before = protocol.streams.fetch_add(1, Ordering::SeqCst);
    if before >= STREAMS_MOST {
        protocol.streams.fetch_sub(1, Ordering::SeqCst);
        (protocol.watch)(Seen::Full);
        let mut full = error(StatusCode::SERVICE_UNAVAILABLE, "too many screens are open");
        full.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
        return full;
    }
    let me = screen_name(listener.screen.as_deref());
    let open = Open {
        streams: Arc::clone(&protocol.streams),
        screen: me.clone(),
        watch: Arc::clone(&protocol.watch),
    };
    (protocol.watch)(Seen::Opened {
        screen: me.clone(),
        open: before + 1,
    });
    let stream = stream_for(BroadcastStream::new(protocol.views.subscribe()), me, open);
    // The keep-alive is a comment every 15 seconds, so a dead connection is
    // noticed; it carries nothing and costs one line.
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

fn stream_for(
    views: BroadcastStream<Sent>,
    me: Option<String>,
    open: Open,
) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    // A screen that fell too far behind gets an error from the broadcast;
    // ending its stream makes it reconnect and ask for its view again.
    views.take_while(Result::is_ok).filter_map(move |sent| {
        let _held = &open;
        let sent = sent.ok()?;
        let mine = sent.screen.is_none() || sent.screen == me;
        mine.then(|| Ok(SseEvent::default().data(&*sent.view)))
    })
}

async fn not_found() -> Response {
    error(StatusCode::NOT_FOUND, "nothing is at this address")
}

fn wrong_method(allow: &'static str) -> Response {
    let mut wrong = error(
        StatusCode::METHOD_NOT_ALLOWED,
        "this address does not take that method",
    );
    wrong
        .headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static(allow));
    wrong
}

/// The listener's routes. `screens` is the folder of built screens, served
/// at the root when given.
pub fn router(protocol: Protocol, screens: Option<PathBuf>) -> Router {
    let api = Router::new()
        .route(
            INTENT_PATH,
            post(intent).fallback(|| async { wrong_method("POST") }),
        )
        .route(
            SESSION_PATH,
            post(session).fallback(|| async { wrong_method("POST") }),
        )
        .route(
            VIEWS_PATH,
            get(views).fallback(|| async { wrong_method("GET, HEAD") }),
        )
        .layer(DefaultBodyLimit::max(LIMITS.intent_bytes))
        .with_state(protocol.clone());
    let routes = match screens {
        Some(folder) => api.fallback_service(
            get_service(ServeDir::new(folder).not_found_service(get(not_found)))
                .fallback(|| async { wrong_method("GET, HEAD") }),
        ),
        None => api.fallback(not_found),
    };
    routes.layer(middleware::from_fn_with_state(protocol, guard))
}
