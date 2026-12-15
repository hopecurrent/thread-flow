// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The protocol over HTTP, driven in process: every request is built by
//! hand and given to the router, so no test opens a socket.

mod common;

use axum::Router;
use axum::body::Body;
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use common::{Scratch, WAIT};
use rstest::rstest;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use thread_flow_protocol::{Intent, LIMITS, View, ViewRef};
use thread_flow_server::http::{
    CONTENT_SECURITY_POLICY, INTENT_PATH, Protocol, SCREEN_HEADER, SCREEN_NAME_BYTES,
    SCREEN_ORIGINS, SESSION_COOKIE, SESSION_PATH, STREAMS_MOST, Seen as Told, Sent,
    TOKEN_BYTES_LEAST, TOKEN_HEADER, VIEWS_KEPT, VIEWS_PATH, as_json, router,
};
use tokio::sync::broadcast;
use tokio_stream::StreamExt;
use tower::ServiceExt;

/// The port the protocol under test calls its own. Nothing listens on it.
const PORT: u16 = 1421;

/// The listener's own address, as a browser names it.
const HOST: &str = "127.0.0.1:1421";

/// The smallest intent.
const SHOW_LIST: &str = r#"{"kind":"show","view":{"kind":"list"}}"#;

type Seen = Arc<Mutex<Vec<(Intent, Option<String>)>>>;

/// A protocol whose core is a list: every intent it is handed, and the
/// sender of the views going up.
struct Fixture {
    app: Router,
    seen: Seen,
    views: broadcast::Sender<Sent>,
}

impl Fixture {
    /// A protocol as `shape` leaves it, serving `screens`.
    fn shaped(
        core_is_there: bool,
        screens: Option<PathBuf>,
        shape: impl FnOnce(Protocol) -> Protocol,
    ) -> Fixture {
        let seen = Seen::default();
        let log = Arc::clone(&seen);
        let (views, _) = broadcast::channel(VIEWS_KEPT);
        let protocol = Protocol::new(
            Arc::new(move |intent, screen| {
                log.lock()
                    .expect("no test panics holding this")
                    .push((intent, screen));
                core_is_there
            }),
            views.clone(),
            PORT,
        );
        Fixture {
            app: router(shape(protocol), screens),
            seen,
            views,
        }
    }

    /// A protocol that serves `screens` and takes pages from `origins`
    /// besides its own and the shell's.
    fn build(core_is_there: bool, screens: Option<PathBuf>, origins: &[&str]) -> Fixture {
        Fixture::shaped(core_is_there, screens, |protocol| {
            origins
                .iter()
                .fold(protocol, |protocol, origin| protocol.allowing(origin))
        })
    }

    /// A protocol behind a door that opens to [`TOKEN`].
    fn locked() -> Fixture {
        Fixture::shaped(true, None, |protocol| protocol.locked(TOKEN))
    }

    fn with(core_is_there: bool, screens: Option<&Scratch>) -> Fixture {
        Fixture::build(
            core_is_there,
            screens.map(|folder| folder.path().to_path_buf()),
            &[],
        )
    }

    fn new() -> Fixture {
        Fixture::with(true, None)
    }

    async fn ask(&self, request: Request<Body>) -> Response {
        match self.app.clone().oneshot(request).await {
            Ok(response) => response,
            Err(never) => match never {},
        }
    }

    fn seen(&self) -> Vec<(Intent, Option<String>)> {
        self.seen
            .lock()
            .expect("no test panics holding this")
            .clone()
    }

    fn send(&self, screen: Option<&str>, view: &View) {
        self.views
            .send(Sent {
                screen: screen.map(str::to_owned),
                view: as_json(view),
            })
            .expect("a stream is listening");
    }
}

/// A request to the listener's own address.
fn to(method: Method, path: &str) -> axum::http::request::Builder {
    Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, HOST)
}

fn get(path: &str) -> Request<Body> {
    to(Method::GET, path)
        .body(Body::empty())
        .expect("the request is well formed")
}

fn post_intent(body: impl Into<Body>) -> Request<Body> {
    to(Method::POST, INTENT_PATH)
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.into())
        .expect("the request is well formed")
}

fn post_intent_from(screen: &[u8]) -> Request<Body> {
    to(Method::POST, INTENT_PATH)
        .header(
            SCREEN_HEADER,
            HeaderValue::from_bytes(screen).expect("the bytes may be a header"),
        )
        .body(Body::from(SHOW_LIST))
        .expect("the request is well formed")
}

async fn bytes_of(response: Response) -> Vec<u8> {
    axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body can be read")
        .to_vec()
}

async fn json_of(response: Response) -> Value {
    serde_json::from_slice(&bytes_of(response).await).expect("the body is JSON")
}

fn header_of<'a>(response: &'a Response, name: &HeaderName) -> Option<&'a str> {
    response
        .headers()
        .get(name)
        .map(|value| value.to_str().expect("the header is text"))
}

/// A 405 in the one error shape, naming the methods the address takes.
async fn assert_wrong_method(response: Response, allow: &str) {
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(header_of(&response, &header::ALLOW), Some(allow));
    assert_eq!(
        json_of(response).await,
        json!({ "error": "this address does not take that method" })
    );
}

/// A 404 in the one error shape.
async fn assert_not_found(response: Response) {
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_of(response).await,
        json!({ "error": "nothing is at this address" })
    );
}

fn show_list() -> Intent {
    Intent::Show {
        view: ViewRef::List,
    }
}

fn go_to_help() -> View {
    View::Go {
        view: ViewRef::Help,
    }
}

/// An open stream of views.
struct Stream(axum::body::BodyDataStream);

impl Stream {
    /// Opens the stream at `path`, which must be answered with 200.
    async fn open(fixture: &Fixture, path: &str) -> Stream {
        let response = fixture.ask(get(path)).await;
        assert_eq!(response.status(), StatusCode::OK);
        Stream(response.into_body().into_data_stream())
    }

    /// The next view on the stream, as JSON text, or none when the stream
    /// ended. Keep-alive comments are passed over.
    async fn next(&mut self) -> Option<String> {
        loop {
            let frame = tokio::time::timeout(WAIT, self.0.next())
                .await
                .expect("the stream says something within the wait")?
                .expect("the stream does not fail");
            let frame = String::from_utf8(frame.to_vec()).expect("a frame is UTF-8");
            if let Some(data) = frame.strip_prefix("data: ") {
                let data = data
                    .strip_suffix("\n\n")
                    .expect("a frame ends with an empty line");
                return Some(data.to_owned());
            }
            assert!(
                frame.starts_with(':'),
                "neither data nor a comment: {frame:?}"
            );
        }
    }
}

// The names the two sides share.

/// The server answers `/intent`, `/session`, and `/views`, and serves the built screens
/// at every other address (`PROG-paths`).
#[test]
fn the_shared_names_are_the_ones_the_screens_use() {
    assert_eq!(INTENT_PATH, "/intent");
    assert_eq!(VIEWS_PATH, "/views");
    assert_eq!(SCREEN_HEADER, "x-thread-flow-screen");
}

#[test]
fn the_bounds_are_eight_streams_256_views_and_64_bytes_of_name() {
    assert_eq!(STREAMS_MOST, 8);
    assert_eq!(VIEWS_KEPT, 256);
    assert_eq!(SCREEN_NAME_BYTES, 64);
}

#[test]
fn the_screen_origins_are_the_shells_web_view_and_nothing_else() {
    assert_eq!(
        SCREEN_ORIGINS,
        ["tauri://localhost", "http://tauri.localhost"]
    );
}

/// Every answer sets the content security policy (`PROG-guard`).
#[test]
fn the_content_security_policy_lets_a_page_reach_only_itself() {
    assert_eq!(
        CONTENT_SECURITY_POLICY,
        "default-src 'self'; connect-src 'self'; frame-ancestors 'none'"
    );
}

// as_json, Sent and Protocol::new.

#[test]
fn as_json_writes_the_changed_view_by_its_kind() {
    assert_eq!(&*as_json(&View::Changed), r#"{"kind":"changed"}"#);
}

#[test]
fn as_json_writes_a_view_the_screens_types_read_back() {
    let view = go_to_help();
    let back: View = serde_json::from_str(&as_json(&view)).expect("the JSON is a view");
    assert_eq!(back, view);
}

#[test]
fn as_json_writes_a_view_on_one_line() {
    assert!(!as_json(&go_to_help()).contains('\n'));
}

#[test]
fn a_new_protocol_keeps_its_port_and_its_views() {
    let (views, mut listener) = broadcast::channel(4);
    let protocol = Protocol::new(Arc::new(|_, _| true), views, 4321);
    assert_eq!(protocol.port, 4321);
    protocol
        .views
        .send(Sent {
            screen: Some(String::from("a")),
            view: as_json(&View::Changed),
        })
        .expect("the listener is there");
    let sent = listener.try_recv().expect("the view went up");
    assert_eq!(sent.screen.as_deref(), Some("a"));
    assert_eq!(&*sent.view, r#"{"kind":"changed"}"#);
}

#[test]
fn a_new_protocol_hands_intents_to_what_it_was_given() {
    let (views, _) = broadcast::channel(4);
    let protocol = Protocol::new(Arc::new(|_, screen| screen.is_some()), views, PORT);
    assert!((protocol.intents)(show_list(), Some(String::from("a"))));
    assert!(!(protocol.intents)(show_list(), None));
}

// POST /intent.

#[tokio::test]
async fn a_valid_intent_is_answered_202_with_an_empty_object() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(bytes_of(response).await, b"{}");
}

#[tokio::test]
async fn a_valid_intent_is_answered_as_json() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        Some("application/json")
    );
}

#[tokio::test]
async fn a_valid_intent_is_handed_to_the_core_once() {
    let fixture = Fixture::new();
    fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(fixture.seen(), [(show_list(), None)]);
}

#[tokio::test]
async fn an_intent_posted_without_a_content_type_is_accepted() {
    let fixture = Fixture::new();
    let request = to(Method::POST, INTENT_PATH)
        .body(Body::from(SHOW_LIST))
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(fixture.seen(), [(show_list(), None)]);
}

#[tokio::test]
async fn an_intent_is_handed_over_with_the_screen_its_header_names() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent_from(b"screen-a")).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(
        fixture.seen(),
        [(show_list(), Some(String::from("screen-a")))]
    );
}

/// A screen's name is 1 to 64 ASCII bytes, and any other name is no name
/// (`PROG-screen`).
#[tokio::test]
async fn a_screen_name_of_64_bytes_is_kept() {
    let fixture = Fixture::new();
    let name = "a".repeat(SCREEN_NAME_BYTES);
    fixture.ask(post_intent_from(name.as_bytes())).await;
    assert_eq!(fixture.seen(), [(show_list(), Some(name))]);
}

#[tokio::test]
async fn an_intent_with_too_long_a_screen_name_is_accepted_for_every_screen() {
    let fixture = Fixture::new();
    let name = "a".repeat(SCREEN_NAME_BYTES + 1);
    let response = fixture.ask(post_intent_from(name.as_bytes())).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(fixture.seen(), [(show_list(), None)]);
}

#[tokio::test]
async fn an_intent_with_a_screen_name_that_is_not_ascii_is_accepted_for_every_screen() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent_from("écran".as_bytes())).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(fixture.seen(), [(show_list(), None)]);
}

#[tokio::test]
async fn an_intent_with_an_empty_screen_name_is_accepted_for_every_screen() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent_from(b"")).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(fixture.seen(), [(show_list(), None)]);
}

#[tokio::test]
async fn a_body_that_is_not_json_is_answered_400() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent("not json")).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

/// An HTTP error is one JSON object holding `error` and one plain sentence
/// (`PROG-error`).
#[tokio::test]
async fn a_bad_intent_is_answered_in_the_one_error_shape() {
    let fixture = Fixture::new();
    let body = r#"{"kind":"report","card":1,"result":""}"#;
    let response = fixture.ask(post_intent(body)).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        Some("application/json")
    );
    assert_eq!(
        bytes_of(response).await,
        br#"{"error":"the text is empty"}"#
    );
}

/// The error object holds one text field (`PROG-error`).
#[tokio::test]
async fn an_error_answer_holds_one_field_which_is_text() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent("not json")).await;
    let body = json_of(response).await;
    let fields = body.as_object().expect("the answer is an object");
    assert_eq!(fields.len(), 1);
    assert!(fields["error"].is_string());
}

#[tokio::test]
async fn an_intent_of_an_unknown_kind_is_answered_400() {
    let fixture = Fixture::new();
    let response = fixture
        .ask(post_intent(r#"{"kind":"erase-everything"}"#))
        .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_empty_body_is_answered_400() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent(Body::empty())).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_bad_intent_is_not_handed_to_the_core() {
    let fixture = Fixture::new();
    fixture.ask(post_intent("not json")).await;
    assert!(fixture.seen().is_empty());
}

/// A valid intent padded with spaces to `bytes` bytes.
fn padded_intent(bytes: usize) -> String {
    format!("{SHOW_LIST:<bytes$}")
}

#[tokio::test]
async fn an_intent_of_exactly_the_largest_size_is_accepted() {
    let fixture = Fixture::new();
    let body = padded_intent(LIMITS.intent_bytes);
    assert_eq!(body.len(), LIMITS.intent_bytes, "the test's own premise");
    let response = fixture.ask(post_intent(body)).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
}

/// An intent larger than 16,384 bytes is refused with 413 (`PROG-body`).
#[tokio::test]
async fn an_intent_one_byte_over_the_largest_size_is_answered_413() {
    let fixture = Fixture::new();
    let response = fixture
        .ask(post_intent(padded_intent(LIMITS.intent_bytes + 1)))
        .await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn an_intent_over_the_largest_size_is_not_handed_to_the_core() {
    let fixture = Fixture::new();
    fixture
        .ask(post_intent(padded_intent(LIMITS.intent_bytes + 1)))
        .await;
    assert!(fixture.seen().is_empty());
}

/// The module names "the spec's one error shape for an HTTP answer"; the
/// answer to a body that is too large is an HTTP answer.
#[tokio::test]
async fn an_intent_over_the_largest_size_is_answered_in_the_one_error_shape() {
    let fixture = Fixture::new();
    let response = fixture
        .ask(post_intent(padded_intent(LIMITS.intent_bytes + 1)))
        .await;
    assert_eq!(
        json_of(response).await,
        json!({ "error": "the intent is too large" })
    );
}

#[tokio::test]
async fn an_intent_is_answered_503_when_the_core_is_gone() {
    let fixture = Fixture::with(false, None);
    let response = fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(header_of(&response, &header::RETRY_AFTER), Some("5"));
    assert_eq!(
        json_of(response).await,
        json!({ "error": "the core is stopping" })
    );
}

#[tokio::test]
async fn a_get_of_the_intent_path_is_answered_405() {
    let fixture = Fixture::new();
    let response = fixture.ask(get(INTENT_PATH)).await;
    assert_wrong_method(response, "POST").await;
}

#[tokio::test]
async fn a_get_of_the_intent_path_is_answered_405_when_screens_are_served() {
    let screens = Scratch::new("http-405-screens");
    let fixture = Fixture::with(true, Some(&screens));
    let response = fixture.ask(get(INTENT_PATH)).await;
    assert_wrong_method(response, "POST").await;
}

#[tokio::test]
async fn a_delete_of_the_intent_path_is_answered_405() {
    let fixture = Fixture::new();
    let request = to(Method::DELETE, INTENT_PATH)
        .body(Body::empty())
        .expect("the request is well formed");
    assert_wrong_method(fixture.ask(request).await, "POST").await;
}

#[tokio::test]
async fn a_post_to_the_views_path_is_answered_405() {
    let fixture = Fixture::new();
    let request = to(Method::POST, VIEWS_PATH)
        .body(Body::empty())
        .expect("the request is well formed");
    assert_wrong_method(fixture.ask(request).await, "GET, HEAD").await;
}

#[tokio::test]
async fn a_path_nothing_serves_is_answered_404() {
    let fixture = Fixture::new();
    assert_not_found(fixture.ask(get("/no/such/thing")).await).await;
}

// GET /views.

/// Each view goes out as one server-sent event (`PROG-views`).
#[tokio::test]
async fn the_views_are_a_stream_of_server_sent_events() {
    let fixture = Fixture::new();
    let response = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        Some("text/event-stream")
    );
}

#[tokio::test]
async fn a_view_goes_up_the_stream_as_one_data_frame_of_json() {
    let fixture = Fixture::new();
    let mut stream = Stream::open(&fixture, VIEWS_PATH).await;
    fixture.send(None, &View::Changed);
    assert_eq!(
        stream.next().await.as_deref(),
        Some(r#"{"kind":"changed"}"#)
    );
}

#[tokio::test]
async fn views_go_up_the_stream_in_the_order_they_were_sent() {
    let fixture = Fixture::new();
    let mut stream = Stream::open(&fixture, VIEWS_PATH).await;
    fixture.send(None, &go_to_help());
    fixture.send(None, &View::Changed);
    assert_eq!(
        stream.next().await,
        Some(as_json(&go_to_help()).to_string())
    );
    assert_eq!(
        stream.next().await,
        Some(as_json(&View::Changed).to_string())
    );
}

/// A view addressed to one screen goes to that screen alone (`PROG-views`).
#[tokio::test]
async fn a_view_for_a_screen_goes_to_the_stream_that_named_that_screen() {
    let fixture = Fixture::new();
    let mut stream = Stream::open(&fixture, "/views?screen=a").await;
    fixture.send(Some("a"), &go_to_help());
    assert_eq!(
        stream.next().await,
        Some(as_json(&go_to_help()).to_string())
    );
}

#[tokio::test]
async fn a_view_for_screen_a_does_not_go_to_the_stream_of_screen_b() {
    let fixture = Fixture::new();
    let mut b = Stream::open(&fixture, "/views?screen=b").await;
    fixture.send(Some("a"), &go_to_help());
    fixture.send(Some("b"), &View::Changed);
    // The first thing b hears is its own view, so a's never came.
    assert_eq!(b.next().await, Some(as_json(&View::Changed).to_string()));
}

#[tokio::test]
async fn a_view_for_a_screen_does_not_go_to_a_stream_that_named_no_screen() {
    let fixture = Fixture::new();
    let mut nameless = Stream::open(&fixture, VIEWS_PATH).await;
    fixture.send(Some("a"), &go_to_help());
    fixture.send(None, &View::Changed);
    assert_eq!(
        nameless.next().await,
        Some(as_json(&View::Changed).to_string())
    );
}

#[tokio::test]
async fn a_changed_view_goes_to_every_stream() {
    let fixture = Fixture::new();
    let mut a = Stream::open(&fixture, "/views?screen=a").await;
    let mut b = Stream::open(&fixture, "/views?screen=b").await;
    let mut nameless = Stream::open(&fixture, VIEWS_PATH).await;
    fixture.send(None, &View::Changed);
    let changed = Some(String::from(r#"{"kind":"changed"}"#));
    assert_eq!(a.next().await, changed);
    assert_eq!(b.next().await, changed);
    assert_eq!(nameless.next().await, changed);
}

#[tokio::test]
async fn two_streams_that_name_the_same_screen_both_get_its_views() {
    let fixture = Fixture::new();
    let mut first = Stream::open(&fixture, "/views?screen=a").await;
    let mut second = Stream::open(&fixture, "/views?screen=a").await;
    fixture.send(Some("a"), &go_to_help());
    assert_eq!(first.next().await, Some(as_json(&go_to_help()).to_string()));
    assert_eq!(
        second.next().await,
        Some(as_json(&go_to_help()).to_string())
    );
}

#[tokio::test]
async fn a_stream_with_too_long_a_screen_name_gets_only_the_views_for_every_screen() {
    let fixture = Fixture::new();
    let name = "a".repeat(SCREEN_NAME_BYTES + 1);
    let mut stream = Stream::open(&fixture, &format!("/views?screen={name}")).await;
    fixture.send(Some(&name), &go_to_help());
    fixture.send(None, &View::Changed);
    assert_eq!(
        stream.next().await,
        Some(as_json(&View::Changed).to_string())
    );
}

#[tokio::test]
async fn a_view_sent_before_a_stream_opened_does_not_go_up_it() {
    let fixture = Fixture::new();
    let mut early = Stream::open(&fixture, VIEWS_PATH).await;
    fixture.send(None, &go_to_help());
    let mut late = Stream::open(&fixture, VIEWS_PATH).await;
    fixture.send(None, &View::Changed);
    assert_eq!(late.next().await, Some(as_json(&View::Changed).to_string()));
    assert_eq!(early.next().await, Some(as_json(&go_to_help()).to_string()));
}

#[tokio::test]
async fn a_stream_that_falls_more_than_the_kept_views_behind_is_ended() {
    let fixture = Fixture::new();
    let mut stream = Stream::open(&fixture, VIEWS_PATH).await;
    send_changes(&fixture, VIEWS_KEPT + 1);
    assert_eq!(stream.next().await, None);
}

#[tokio::test]
async fn a_stream_that_is_exactly_the_kept_views_behind_loses_none() {
    let fixture = Fixture::new();
    let mut stream = Stream::open(&fixture, VIEWS_PATH).await;
    send_changes(&fixture, VIEWS_KEPT);
    drain_kept(&mut stream, VIEWS_KEPT).await;
}

async fn open_the_most_streams(fixture: &Fixture) -> Vec<Response> {
    let mut open = Vec::new();
    for _ in 0..STREAMS_MOST {
        let response = fixture.ask(get(VIEWS_PATH)).await;
        assert_eq!(response.status(), StatusCode::OK);
        open.push(response);
    }
    open
}

/// Send `count` views, each saying the list changed.
fn send_changes(fixture: &Fixture, count: usize) {
    (0..count).for_each(|_| fixture.send(None, &View::Changed));
}

/// Take `count` views from the stream, each of which must be there.
async fn drain_kept(stream: &mut Stream, count: usize) {
    for _ in 0..count {
        assert!(stream.next().await.is_some(), "a view went missing");
    }
}

/// Ask for `count` streams at the door without a token, each refused.
async fn refuse_locked(fixture: &Fixture, count: usize) {
    for _ in 0..count {
        let refused = fixture.ask(views_carrying(&[])).await;
        assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
    }
}

/// Open `count` streams past the door, each accepted.
async fn open_locked(fixture: &Fixture, count: usize) -> Vec<Response> {
    let mut open = Vec::new();
    for _ in 0..count {
        let response = fixture
            .ask(views_carrying(&[(token_header(), TOKEN)]))
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        open.push(response);
    }
    open
}

/// Ask for `count` streams from a host that is not the listener's, each refused.
async fn refuse_hosts(fixture: &Fixture, count: usize) {
    for _ in 0..count {
        let request = Request::builder()
            .uri(VIEWS_PATH)
            .header(header::HOST, "evil.example")
            .body(Body::empty())
            .expect("the request is well formed");
        assert_eq!(fixture.ask(request).await.status(), StatusCode::FORBIDDEN);
    }
}

/// At most 8 streams are open, and a ninth is refused with 503 and a `Retry-After`
/// of 5 seconds (`PROG-views`).
#[tokio::test]
async fn the_ninth_stream_is_answered_503_with_a_time_to_try_again() {
    let fixture = Fixture::new();
    let _open = open_the_most_streams(&fixture).await;
    let response = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(header_of(&response, &header::RETRY_AFTER), Some("5"));
    assert_eq!(
        json_of(response).await,
        json!({ "error": "too many screens are open" })
    );
}

#[tokio::test]
async fn a_refused_stream_takes_no_place_of_its_own() {
    let fixture = Fixture::new();
    let mut open = open_the_most_streams(&fixture).await;
    let refused_a = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(refused_a.status(), StatusCode::SERVICE_UNAVAILABLE);
    let refused_b = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(refused_b.status(), StatusCode::SERVICE_UNAVAILABLE);
    let refused_c = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(refused_c.status(), StatusCode::SERVICE_UNAVAILABLE);
    open.pop();
    let response = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_dropped_stream_frees_its_place() {
    let fixture = Fixture::new();
    let mut open = open_the_most_streams(&fixture).await;
    open.pop();
    let response = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_freed_place_is_one_place_and_no_more() {
    let fixture = Fixture::new();
    let mut open = open_the_most_streams(&fixture).await;
    open.pop();
    open.push(fixture.ask(get(VIEWS_PATH)).await);
    let response = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn intents_are_still_accepted_while_every_stream_is_taken() {
    let fixture = Fixture::new();
    let _open = open_the_most_streams(&fixture).await;
    let response = fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
}

// The guard: the Host header.

async fn status_for_host(host: Option<&str>) -> StatusCode {
    let fixture = Fixture::new();
    let mut request = Request::builder().method(Method::POST).uri(INTENT_PATH);
    if let Some(host) = host {
        request = request.header(header::HOST, host);
    }
    let request = request
        .body(Body::from(SHOW_LIST))
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    if response.status() == StatusCode::FORBIDDEN {
        assert!(
            fixture.seen().is_empty(),
            "a refused intent reached the core"
        );
    }
    response.status()
}

#[tokio::test]
async fn a_request_to_the_loopback_address_and_port_passes() {
    assert_eq!(
        status_for_host(Some("127.0.0.1:1421")).await,
        StatusCode::ACCEPTED
    );
}

#[tokio::test]
async fn a_request_to_localhost_and_the_port_passes() {
    assert_eq!(
        status_for_host(Some("localhost:1421")).await,
        StatusCode::ACCEPTED
    );
}

#[tokio::test]
async fn a_request_with_no_host_is_answered_403() {
    assert_eq!(status_for_host(None).await, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_request_to_another_name_is_answered_403() {
    assert_eq!(
        status_for_host(Some("evil.example:1421")).await,
        StatusCode::FORBIDDEN
    );
}

/// A request whose `Host` is not the server's own is refused (`PROG-guard`).
#[tokio::test]
async fn a_request_to_another_port_is_answered_403() {
    assert_eq!(
        status_for_host(Some("127.0.0.1:1422")).await,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_request_to_the_address_with_no_port_is_answered_403() {
    assert_eq!(
        status_for_host(Some("127.0.0.1")).await,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_request_to_a_name_that_only_starts_as_localhost_is_answered_403() {
    assert_eq!(
        status_for_host(Some("localhost.evil.example:1421")).await,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_refused_host_is_answered_in_the_one_error_shape() {
    let fixture = Fixture::new();
    let request = Request::builder()
        .uri(VIEWS_PATH)
        .header(header::HOST, "evil.example")
        .body(Body::empty())
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        json_of(response).await,
        json!({ "error": "not this program's address" })
    );
}

#[tokio::test]
async fn a_refused_host_takes_no_stream() {
    let fixture = Fixture::new();
    refuse_hosts(&fixture, STREAMS_MOST + 1).await;
    let _open = open_the_most_streams(&fixture).await;
}

/// A refused host is refused before the service hears of the request
/// (`PROG-guard`).
#[tokio::test]
async fn an_intent_to_a_refused_host_does_not_reach_the_core() {
    let fixture = Fixture::new();
    let request = Request::builder()
        .method(Method::POST)
        .uri(INTENT_PATH)
        .header(header::HOST, "evil.example")
        .body(Body::from(SHOW_LIST))
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    assert_eq!(
        (response.status(), fixture.seen()),
        (StatusCode::FORBIDDEN, Vec::new())
    );
}

// The guard: the Origin header.

async fn answer_for_origin(origin: &str) -> (Response, Vec<(Intent, Option<String>)>) {
    answer_for_origin_allowing(origin, &[]).await
}

/// The answer to an intent posted from `origin` to a protocol that was
/// told to allow `allowed` as well.
async fn answer_for_origin_allowing(
    origin: &str,
    allowed: &[&str],
) -> (Response, Vec<(Intent, Option<String>)>) {
    let fixture = Fixture::build(true, None, allowed);
    let request = to(Method::POST, INTENT_PATH)
        .header(header::ORIGIN, origin)
        .body(Body::from(SHOW_LIST))
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    (response, fixture.seen())
}

#[tokio::test]
async fn a_request_with_no_origin_gets_no_allow_origin_header() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        None
    );
}

#[tokio::test]
async fn the_listeners_own_origin_by_address_is_allowed_by_name() {
    let (response, _) = answer_for_origin("http://127.0.0.1:1421").await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some("http://127.0.0.1:1421")
    );
}

#[tokio::test]
async fn the_listeners_own_origin_as_localhost_is_allowed_by_name() {
    let (response, _) = answer_for_origin("http://localhost:1421").await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some("http://localhost:1421")
    );
}

#[rstest]
#[tokio::test]
#[case("tauri://localhost")]
#[case("http://tauri.localhost")]
async fn every_screen_origin_is_allowed_by_name(#[case] origin: &str) {
    let (response, seen) = answer_for_origin(origin).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED, "{origin}");
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some(origin)
    );
    assert_eq!(seen.len(), 1, "{origin}");
}

#[tokio::test]
async fn an_allowed_origin_makes_the_answer_vary_by_origin() {
    let (response, _) = answer_for_origin("tauri://localhost").await;
    assert_eq!(header_of(&response, &header::VARY), Some("origin"));
}

#[tokio::test]
async fn an_origin_from_the_web_is_answered_403_in_the_one_error_shape() {
    let (response, _) = answer_for_origin("https://evil.example").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        json_of(response).await,
        json!({ "error": "not a screen of this program" })
    );
}

#[tokio::test]
async fn an_intent_from_a_refused_origin_does_not_reach_the_core() {
    let (_, seen) = answer_for_origin("https://evil.example").await;
    assert!(seen.is_empty());
}

#[tokio::test]
async fn a_refused_origin_gets_no_allow_origin_header() {
    let (response, _) = answer_for_origin("https://evil.example").await;
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        None
    );
}

#[tokio::test]
async fn the_null_origin_is_answered_403() {
    let (response, _) = answer_for_origin("null").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_listeners_address_over_https_is_not_its_origin() {
    let (response, _) = answer_for_origin("https://127.0.0.1:1421").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn another_port_on_the_loopback_address_is_not_the_listeners_origin() {
    let (response, _) = answer_for_origin("http://127.0.0.1:8080").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn an_origin_that_only_starts_as_a_screen_origin_is_answered_403() {
    let (response, _) = answer_for_origin("http://tauri.localhost.evil.example").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_stream_asked_for_from_a_refused_origin_is_answered_403() {
    let fixture = Fixture::new();
    let request = to(Method::GET, VIEWS_PATH)
        .header(header::ORIGIN, "https://evil.example")
        .body(Body::empty())
        .expect("the request is well formed");
    assert_eq!(fixture.ask(request).await.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_stream_asked_for_from_an_allowed_origin_names_it() {
    let fixture = Fixture::new();
    let request = to(Method::GET, VIEWS_PATH)
        .header(header::ORIGIN, "tauri://localhost")
        .body(Body::empty())
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some("tauri://localhost")
    );
}

// The guard: the preflight.

fn preflight(origin: Option<&str>) -> Request<Body> {
    let mut request = to(Method::OPTIONS, INTENT_PATH);
    if let Some(origin) = origin {
        request = request
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .header(
                header::ACCESS_CONTROL_REQUEST_HEADERS,
                "content-type, x-thread-flow-screen",
            );
    }
    request
        .body(Body::empty())
        .expect("the request is well formed")
}

#[tokio::test]
async fn a_preflight_from_a_screen_origin_is_answered_204_with_nothing_in_it() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(Some("tauri://localhost"))).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(bytes_of(response).await.is_empty());
}

#[tokio::test]
async fn a_preflight_allows_the_methods_the_screens_use() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(Some("tauri://localhost"))).await;
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_METHODS),
        Some("GET, HEAD, POST")
    );
}

#[tokio::test]
async fn a_preflight_allows_the_content_type_the_screen_header_and_the_token_header() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(Some("tauri://localhost"))).await;
    let allowed = header_of(&response, &header::ACCESS_CONTROL_ALLOW_HEADERS)
        .expect("the preflight names the headers");
    let allowed: Vec<&str> = allowed.split(',').map(str::trim).collect();
    assert_eq!(allowed, ["content-type", SCREEN_HEADER, TOKEN_HEADER]);
}

#[tokio::test]
async fn a_preflight_may_be_kept_for_ten_minutes() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(Some("tauri://localhost"))).await;
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_MAX_AGE),
        Some("600")
    );
}

#[tokio::test]
async fn a_preflight_from_a_screen_origin_names_that_origin() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(Some("http://tauri.localhost"))).await;
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some("http://tauri.localhost")
    );
}

#[tokio::test]
async fn a_preflight_with_no_origin_is_answered_204_and_names_no_origin() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(None)).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        None
    );
}

#[tokio::test]
async fn a_preflight_from_the_web_is_answered_403() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(Some("https://evil.example"))).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_METHODS),
        None
    );
}

#[tokio::test]
async fn a_preflight_to_another_host_is_answered_403() {
    let fixture = Fixture::new();
    let request = Request::builder()
        .method(Method::OPTIONS)
        .uri(INTENT_PATH)
        .header(header::HOST, "evil.example")
        .header(header::ORIGIN, "tauri://localhost")
        .body(Body::empty())
        .expect("the request is well formed");
    assert_eq!(fixture.ask(request).await.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_preflight_hands_nothing_to_the_core() {
    let fixture = Fixture::new();
    fixture.ask(preflight(Some("tauri://localhost"))).await;
    assert!(fixture.seen().is_empty());
}

// The guard: an origin allowed by name.

/// The developer's server for the screens: allowed only when the program
/// is started for one.
const DEVELOPER: &str = "http://localhost:1420";

#[tokio::test]
async fn the_developers_origin_is_answered_403_by_default() {
    let (response, seen) = answer_for_origin(DEVELOPER).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        json_of(response).await,
        json!({ "error": "not a screen of this program" })
    );
    assert!(seen.is_empty());
}

#[tokio::test]
async fn a_preflight_from_the_developers_origin_is_answered_403_by_default() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(Some(DEVELOPER))).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        None
    );
}

#[tokio::test]
async fn an_origin_the_protocol_was_told_to_allow_is_allowed_by_name() {
    let (response, seen) = answer_for_origin_allowing(DEVELOPER, &[DEVELOPER]).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some(DEVELOPER)
    );
    assert_eq!(seen.len(), 1);
}

#[tokio::test]
async fn a_preflight_from_an_origin_the_protocol_was_told_to_allow_is_answered_204() {
    let fixture = Fixture::build(true, None, &[DEVELOPER]);
    let response = fixture.ask(preflight(Some(DEVELOPER))).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some(DEVELOPER)
    );
}

#[tokio::test]
async fn allowing_one_origin_allows_no_other() {
    let (response, _) = answer_for_origin_allowing("http://localhost:1419", &[DEVELOPER]).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn allowing_an_origin_keeps_the_shells_origins_allowed() {
    let (response, _) = answer_for_origin_allowing("tauri://localhost", &[DEVELOPER]).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
}

#[rstest]
#[tokio::test]
#[case(DEVELOPER)]
#[case("https://dev.example:8443")]
async fn every_origin_the_protocol_was_told_to_allow_is_allowed(#[case] origin: &str) {
    let both = [DEVELOPER, "https://dev.example:8443"];
    let (response, _) = answer_for_origin_allowing(origin, &both).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED, "{origin}");
}

#[rstest]
#[tokio::test]
#[case("http://localhost:14200")]
#[case("http://localhost:1420/")]
#[case("HTTP://LOCALHOST:1420")]
async fn an_allowed_origin_is_matched_whole_and_by_case(#[case] origin: &str) {
    let (response, _) = answer_for_origin_allowing(origin, &[DEVELOPER]).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin}");
}

#[tokio::test]
async fn an_allowed_origin_does_not_stand_in_for_the_host() {
    let fixture = Fixture::build(true, None, &[DEVELOPER]);
    let request = Request::builder()
        .method(Method::POST)
        .uri(INTENT_PATH)
        .header(header::HOST, "localhost:1420")
        .header(header::ORIGIN, DEVELOPER)
        .body(Body::from(SHOW_LIST))
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        None
    );
    assert!(fixture.seen().is_empty());
}

// The guard: the headers on every answer.

fn assert_security_headers(response: &Response) {
    assert_eq!(
        header_of(response, &header::CONTENT_SECURITY_POLICY),
        Some(CONTENT_SECURITY_POLICY)
    );
    assert_eq!(
        header_of(response, &header::X_CONTENT_TYPE_OPTIONS),
        Some("nosniff")
    );
    assert_eq!(
        header_of(response, &header::REFERRER_POLICY),
        Some("no-referrer")
    );
}

#[tokio::test]
async fn an_accepted_intent_carries_the_security_headers() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_security_headers(&response);
}

#[tokio::test]
async fn a_bad_intent_carries_the_security_headers() {
    let fixture = Fixture::new();
    let response = fixture.ask(post_intent("not json")).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_security_headers(&response);
}

#[tokio::test]
async fn an_intent_that_is_too_large_carries_the_security_headers() {
    let fixture = Fixture::new();
    let response = fixture
        .ask(post_intent(padded_intent(LIMITS.intent_bytes + 1)))
        .await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_security_headers(&response);
}

#[tokio::test]
async fn an_answer_that_the_core_is_gone_carries_the_security_headers() {
    let fixture = Fixture::with(false, None);
    let response = fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_security_headers(&response);
}

#[tokio::test]
async fn a_stream_of_views_carries_the_security_headers() {
    let fixture = Fixture::new();
    let response = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_security_headers(&response);
}

#[tokio::test]
async fn a_refused_stream_carries_the_security_headers() {
    let fixture = Fixture::new();
    let _open = open_the_most_streams(&fixture).await;
    let response = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_security_headers(&response);
}

#[tokio::test]
async fn a_preflight_carries_the_security_headers() {
    let fixture = Fixture::new();
    let response = fixture.ask(preflight(Some("tauri://localhost"))).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_security_headers(&response);
}

#[tokio::test]
async fn a_404_carries_the_security_headers() {
    let fixture = Fixture::new();
    let response = fixture.ask(get("/no/such/thing")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_security_headers(&response);
}

#[tokio::test]
async fn a_405_carries_the_security_headers() {
    let fixture = Fixture::new();
    let response = fixture.ask(get(INTENT_PATH)).await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_security_headers(&response);
}

/// Every answer carries the three headers, and a refusal is an answer.
#[tokio::test]
async fn a_request_refused_for_its_host_carries_the_security_headers() {
    let fixture = Fixture::new();
    let request = Request::builder()
        .uri("/")
        .header(header::HOST, "evil.example")
        .body(Body::empty())
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_security_headers(&response);
}

/// Every answer carries the three headers, and a refusal is an answer.
#[tokio::test]
async fn a_request_refused_for_its_origin_carries_the_security_headers() {
    let (response, _) = answer_for_origin("https://evil.example").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_security_headers(&response);
}

// The screens folder.

fn screens(name: &str) -> Scratch {
    let outer = Scratch::new(name);
    fs::create_dir(outer.join("screens")).expect("the folder can be made");
    fs::write(
        outer.join("screens/index.html"),
        "<!doctype html><p>cards</p>",
    )
    .expect("the page can be written");
    fs::create_dir(outer.join("screens/assets")).expect("the folder can be made");
    fs::write(
        outer.join("screens/assets/app.js"),
        "console.log('screens');",
    )
    .expect("the script can be written");
    fs::write(outer.join("secret.txt"), "outside the screens").expect("written");
    outer
}

/// A protocol that serves the `screens` folder inside `outer`.
fn serving(outer: &Scratch) -> Fixture {
    Fixture::build(true, Some(outer.join("screens")), &[])
}

#[tokio::test]
async fn a_file_in_the_screens_folder_is_served() {
    let outer = screens("http-static-file");
    let fixture = serving(&outer);
    let response = fixture.ask(get("/assets/app.js")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(bytes_of(response).await, b"console.log('screens');");
}

#[tokio::test]
async fn a_served_page_says_it_is_html() {
    let outer = screens("http-static-type");
    let fixture = serving(&outer);
    let response = fixture.ask(get("/index.html")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        Some("text/html")
    );
}

#[tokio::test]
async fn the_root_serves_the_screens_index_page() {
    let outer = screens("http-static-root");
    let fixture = serving(&outer);
    let response = fixture.ask(get("/")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(bytes_of(response).await, b"<!doctype html><p>cards</p>");
}

#[tokio::test]
async fn a_served_file_carries_the_security_headers() {
    let outer = screens("http-static-headers");
    let fixture = serving(&outer);
    let response = fixture.ask(get("/index.html")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_security_headers(&response);
}

#[tokio::test]
async fn a_file_that_is_not_in_the_screens_folder_is_answered_404() {
    let outer = screens("http-static-missing");
    let fixture = serving(&outer);
    let response = fixture.ask(get("/missing.js")).await;
    assert_security_headers(&response);
    assert_not_found(response).await;
}

#[rstest]
#[tokio::test]
#[case("/../secret.txt")]
#[case("/%2e%2e/secret.txt")]
#[case("/assets/../../secret.txt")]
async fn a_path_that_climbs_out_of_the_screens_folder_is_not_served(#[case] path: &str) {
    let outer = screens("http-static-climb");
    let fixture = serving(&outer);
    let response = fixture.ask(get(path)).await;
    assert_ne!(response.status(), StatusCode::OK, "{path}");
    let body = bytes_of(response).await;
    assert!(!body.starts_with(b"outside"), "{path} served the file");
}

#[tokio::test]
async fn a_served_file_is_refused_to_another_host() {
    let outer = screens("http-static-host");
    let fixture = serving(&outer);
    let request = Request::builder()
        .uri("/index.html")
        .header(header::HOST, "evil.example")
        .body(Body::empty())
        .expect("the request is well formed");
    assert_eq!(fixture.ask(request).await.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_intent_path_still_takes_intents_when_screens_are_served() {
    let outer = screens("http-static-intent");
    let fixture = serving(&outer);
    let response = fixture.ask(post_intent(SHOW_LIST)).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn the_root_is_answered_404_when_no_screens_are_served() {
    let fixture = Fixture::new();
    assert_not_found(fixture.ask(get("/")).await).await;
}

#[tokio::test]
async fn a_post_to_a_served_file_is_answered_405() {
    let outer = screens("http-static-post");
    let fixture = serving(&outer);
    let request = to(Method::POST, "/index.html")
        .body(Body::from("x"))
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_security_headers(&response);
}

/// "404 and 405 are also answered in the one error shape."
#[tokio::test]
async fn a_post_to_a_served_file_is_answered_in_the_one_error_shape() {
    let outer = screens("http-static-post-shape");
    let fixture = serving(&outer);
    let request = to(Method::POST, "/index.html")
        .body(Body::from("x"))
        .expect("the request is well formed");
    let body = bytes_of(fixture.ask(request).await).await;
    let read: Value = serde_json::from_slice(&body)
        .unwrap_or_else(|_| panic!("not JSON: {:?}", String::from_utf8_lossy(&body)));
    assert!(read["error"].is_string(), "{read}");
}

// The door: a protocol locked with a token.

/// The token the locked protocol under test opens to.
const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// What a locked protocol sets for a screen that showed the token.
const SET_COOKIE: &str = "thread-flow=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef; \
                          HttpOnly; SameSite=Strict; Path=/";

/// A request to the listener's own address carrying `headers`.
fn carrying(
    method: Method,
    path: &str,
    headers: &[(HeaderName, &str)],
    body: Body,
) -> Request<Body> {
    let request = headers
        .iter()
        .fold(to(method, path), |request, (name, value)| {
            request.header(name, *value)
        });
    request.body(body).expect("the request is well formed")
}

/// The answer of a locked protocol to an intent carrying `headers`, and
/// what reached the core.
async fn locked_intent(headers: &[(HeaderName, &str)]) -> (Response, usize) {
    let fixture = Fixture::locked();
    let request = carrying(Method::POST, INTENT_PATH, headers, Body::from(SHOW_LIST));
    let response = fixture.ask(request).await;
    (response, fixture.seen().len())
}

fn token_header() -> HeaderName {
    HeaderName::from_static(TOKEN_HEADER)
}

async fn assert_locked_out(response: Response) {
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_of(response).await,
        json!({ "error": "this screen has not shown the token" })
    );
}

/// Asserts that an intent carrying `headers` passes the door.
async fn assert_let_in(headers: &[(HeaderName, &str)]) {
    let (response, reached) = locked_intent(headers).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED, "{headers:?}");
    assert_eq!(reached, 1, "{headers:?}");
}

/// Asserts that an intent carrying `headers` is stopped at the door.
async fn assert_kept_out(headers: &[(HeaderName, &str)]) {
    let (response, reached) = locked_intent(headers).await;
    assert_eq!(reached, 0, "a refused intent reached the core: {headers:?}");
    assert_locked_out(response).await;
}

#[test]
fn the_doors_names_are_the_ones_the_screens_use() {
    assert_eq!(SESSION_PATH, "/session");
    assert_eq!(TOKEN_HEADER, "x-token");
    assert_eq!(SESSION_COOKIE, "thread-flow");
}

#[test]
fn the_shortest_token_is_32_bytes() {
    assert_eq!(TOKEN_BYTES_LEAST, 32);
}

/// An intent is taken only from a screen that shows the token (`PROG-token`).
#[tokio::test]
async fn an_intent_with_no_token_is_answered_401_in_the_one_error_shape() {
    assert_kept_out(&[]).await;
}

/// The token is shown in the `x-token` header (`PROG-token`).
#[tokio::test]
async fn an_intent_with_the_token_in_its_header_is_let_in() {
    assert_let_in(&[(token_header(), TOKEN)]).await;
}

#[tokio::test]
async fn an_intent_with_the_token_in_the_session_cookie_is_let_in() {
    let cookie = format!("thread-flow={TOKEN}");
    assert_let_in(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_session_cookie_is_found_first_among_other_cookies() {
    let cookie = format!("thread-flow={TOKEN}; theme=dark; lang=en");
    assert_let_in(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_session_cookie_is_found_in_the_middle_of_other_cookies() {
    let cookie = format!("theme=dark; thread-flow={TOKEN}; lang=en");
    assert_let_in(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_session_cookie_is_found_last_among_other_cookies() {
    let cookie = format!("theme=dark; lang=en; thread-flow={TOKEN}");
    assert_let_in(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_session_cookie_is_found_with_no_space_after_the_semicolon() {
    let cookie = format!("theme=dark;thread-flow={TOKEN};lang=en");
    assert_let_in(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_session_cookie_is_found_in_a_second_cookie_header() {
    let cookie = format!("thread-flow={TOKEN}");
    assert_let_in(&[(header::COOKIE, "theme=dark"), (header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_session_cookie_is_found_in_the_first_of_two_cookie_headers() {
    let cookie = format!("thread-flow={TOKEN}");
    assert_let_in(&[(header::COOKIE, &cookie), (header::COOKIE, "theme=dark")]).await;
}

#[tokio::test]
async fn a_good_token_header_is_enough_beside_a_wrong_cookie() {
    assert_let_in(&[
        (token_header(), TOKEN),
        (header::COOKIE, "thread-flow=wrong"),
    ])
    .await;
}

#[tokio::test]
async fn a_good_cookie_is_enough_beside_a_wrong_token_header() {
    let cookie = format!("thread-flow={TOKEN}");
    assert_let_in(&[(token_header(), "wrong"), (header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn a_wrong_token_of_the_same_length_is_kept_out() {
    let wrong = TOKEN.replacen('f', "e", 1);
    assert_eq!(wrong.len(), TOKEN.len(), "the test's own premise");
    assert_kept_out(&[(token_header(), &wrong)]).await;
}

#[tokio::test]
async fn a_token_that_differs_only_in_its_last_character_is_kept_out() {
    let wrong = format!("{}0", &TOKEN[..TOKEN.len() - 1]);
    assert_kept_out(&[(token_header(), &wrong)]).await;
}

#[tokio::test]
async fn a_prefix_of_the_token_is_kept_out() {
    assert_kept_out(&[(token_header(), &TOKEN[..TOKEN.len() - 1])]).await;
}

#[tokio::test]
async fn the_token_with_more_after_it_is_kept_out() {
    let longer = format!("{TOKEN}0");
    assert_kept_out(&[(token_header(), &longer)]).await;
}

#[tokio::test]
async fn an_empty_token_header_is_kept_out() {
    assert_kept_out(&[(token_header(), "")]).await;
}

#[tokio::test]
async fn the_token_in_another_case_is_kept_out() {
    let upper = TOKEN.to_uppercase();
    assert_ne!(upper, TOKEN, "the test's own premise");
    assert_kept_out(&[(token_header(), &upper)]).await;
}

#[tokio::test]
async fn a_wrong_token_in_the_session_cookie_is_kept_out() {
    let wrong = format!("thread-flow={}", TOKEN.replacen('f', "e", 1));
    assert_kept_out(&[(header::COOKIE, &wrong)]).await;
}

#[tokio::test]
async fn an_empty_session_cookie_is_kept_out() {
    assert_kept_out(&[(header::COOKIE, "thread-flow=")]).await;
}

#[tokio::test]
async fn a_cookie_whose_name_only_ends_with_the_sessions_name_is_kept_out() {
    let cookie = format!("xthread-flow={TOKEN}");
    assert_kept_out(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn a_cookie_whose_name_only_starts_with_the_sessions_name_is_kept_out() {
    let cookie = format!("thread-flowx={TOKEN}");
    assert_kept_out(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_sessions_name_in_another_case_is_kept_out() {
    let cookie = format!("Thread-Flow={TOKEN}");
    assert_kept_out(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_token_as_the_value_of_another_cookie_is_kept_out() {
    let cookie = format!("theme={TOKEN}; other=thread-flow");
    assert_kept_out(&[(header::COOKIE, &cookie)]).await;
}

#[tokio::test]
async fn the_token_in_the_screen_header_is_kept_out() {
    assert_kept_out(&[(HeaderName::from_static(SCREEN_HEADER), TOKEN)]).await;
}

// The door comes before the body.

#[tokio::test]
async fn an_intent_that_is_too_large_with_no_token_is_answered_401_not_413() {
    let fixture = Fixture::locked();
    let response = fixture
        .ask(post_intent(padded_intent(LIMITS.intent_bytes + 1)))
        .await;
    assert_locked_out(response).await;
}

#[tokio::test]
async fn a_malformed_intent_with_no_token_is_answered_401_not_400() {
    let fixture = Fixture::locked();
    let response = fixture.ask(post_intent("not json")).await;
    assert_locked_out(response).await;
}

#[tokio::test]
async fn an_intent_that_is_too_large_with_the_token_is_answered_413() {
    let fixture = Fixture::locked();
    let body = Body::from(padded_intent(LIMITS.intent_bytes + 1));
    let request = carrying(Method::POST, INTENT_PATH, &[(token_header(), TOKEN)], body);
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn a_malformed_intent_with_the_token_is_answered_400() {
    let fixture = Fixture::locked();
    let request = carrying(
        Method::POST,
        INTENT_PATH,
        &[(token_header(), TOKEN)],
        Body::from("not json"),
    );
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

// The door on the stream of views.

fn views_carrying(headers: &[(HeaderName, &str)]) -> Request<Body> {
    carrying(Method::GET, VIEWS_PATH, headers, Body::empty())
}

#[tokio::test]
async fn a_stream_asked_for_with_no_token_is_answered_401() {
    let fixture = Fixture::locked();
    assert_locked_out(fixture.ask(views_carrying(&[])).await).await;
}

#[tokio::test]
async fn a_stream_asked_for_with_a_wrong_cookie_is_answered_401() {
    let fixture = Fixture::locked();
    let request = views_carrying(&[(header::COOKIE, "thread-flow=wrong")]);
    assert_locked_out(fixture.ask(request).await).await;
}

#[tokio::test]
async fn a_stream_asked_for_with_the_token_header_is_opened() {
    let fixture = Fixture::locked();
    let response = fixture
        .ask(views_carrying(&[(token_header(), TOKEN)]))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_stream_asked_for_with_the_session_cookie_is_opened_and_carries_views() {
    let fixture = Fixture::locked();
    let cookie = format!("thread-flow={TOKEN}");
    let response = fixture
        .ask(views_carrying(&[(header::COOKIE, &cookie)]))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = Stream(response.into_body().into_data_stream());
    fixture.send(None, &View::Changed);
    assert_eq!(
        stream.next().await.as_deref(),
        Some(r#"{"kind":"changed"}"#)
    );
}

#[tokio::test]
async fn a_stream_refused_at_the_door_takes_no_place() {
    let fixture = Fixture::locked();
    refuse_locked(&fixture, STREAMS_MOST + 1).await;
    let _open = open_locked(&fixture, STREAMS_MOST).await;
}

#[tokio::test]
async fn the_door_answers_before_the_count_of_streams_does() {
    let fixture = Fixture::locked();
    let _open = open_locked(&fixture, STREAMS_MOST).await;
    assert_locked_out(fixture.ask(views_carrying(&[])).await).await;
    let full = fixture
        .ask(views_carrying(&[(token_header(), TOKEN)]))
        .await;
    assert_eq!(full.status(), StatusCode::SERVICE_UNAVAILABLE);
}

// The session.

fn session_carrying(headers: &[(HeaderName, &str)]) -> Request<Body> {
    carrying(Method::POST, SESSION_PATH, headers, Body::empty())
}

#[tokio::test]
async fn showing_the_token_gets_a_session_cookie() {
    let fixture = Fixture::locked();
    let response = fixture
        .ask(session_carrying(&[(token_header(), TOKEN)]))
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(header_of(&response, &header::SET_COOKIE), Some(SET_COOKIE));
    assert!(bytes_of(response).await.is_empty());
}

#[test]
fn the_session_cookie_holds_the_token_under_the_sessions_name() {
    assert!(SET_COOKIE.starts_with(&format!("{SESSION_COOKIE}={TOKEN}; ")));
}

#[tokio::test]
async fn the_session_cookie_a_screen_got_lets_its_next_intent_in() {
    let fixture = Fixture::locked();
    let response = fixture
        .ask(session_carrying(&[(token_header(), TOKEN)]))
        .await;
    let set = header_of(&response, &header::SET_COOKIE).expect("the session sets a cookie");
    let pair = set.split(';').next().expect("a cookie has a pair");
    let request = carrying(
        Method::POST,
        INTENT_PATH,
        &[(header::COOKIE, pair)],
        Body::from(SHOW_LIST),
    );
    assert_eq!(fixture.ask(request).await.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn a_screen_that_holds_the_session_cookie_is_given_it_again() {
    let fixture = Fixture::locked();
    let cookie = format!("thread-flow={TOKEN}");
    let response = fixture
        .ask(session_carrying(&[(header::COOKIE, &cookie)]))
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(header_of(&response, &header::SET_COOKIE), Some(SET_COOKIE));
}

#[tokio::test]
async fn a_session_asked_for_with_no_token_is_answered_401_and_sets_no_cookie() {
    let fixture = Fixture::locked();
    let response = fixture.ask(session_carrying(&[])).await;
    assert_eq!(header_of(&response, &header::SET_COOKIE), None);
    assert_locked_out(response).await;
}

#[tokio::test]
async fn a_session_asked_for_with_a_wrong_token_is_answered_401_and_sets_no_cookie() {
    let fixture = Fixture::locked();
    let wrong = TOKEN.replacen('f', "e", 1);
    let response = fixture
        .ask(session_carrying(&[(token_header(), &wrong)]))
        .await;
    assert_eq!(header_of(&response, &header::SET_COOKIE), None);
    assert_locked_out(response).await;
}

#[tokio::test]
async fn a_get_of_the_session_path_is_answered_405() {
    let fixture = Fixture::locked();
    let request = carrying(
        Method::GET,
        SESSION_PATH,
        &[(token_header(), TOKEN)],
        Body::empty(),
    );
    let response = fixture.ask(request).await;
    assert_eq!(header_of(&response, &header::SET_COOKIE), None);
    assert_wrong_method(response, "POST").await;
}

#[tokio::test]
async fn a_session_hands_nothing_to_the_core() {
    let fixture = Fixture::locked();
    fixture
        .ask(session_carrying(&[(token_header(), TOKEN)]))
        .await;
    assert!(fixture.seen().is_empty());
}

#[tokio::test]
async fn a_protocol_with_no_door_answers_a_session_204_with_no_cookie() {
    let fixture = Fixture::new();
    let response = fixture.ask(session_carrying(&[])).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(header_of(&response, &header::SET_COOKIE), None);
}

#[tokio::test]
async fn a_protocol_with_no_door_answers_a_get_of_the_session_path_405() {
    let fixture = Fixture::new();
    assert_wrong_method(fixture.ask(get(SESSION_PATH)).await, "POST").await;
}

// The door and the guard.

#[tokio::test]
async fn a_preflight_passes_a_locked_protocol_with_no_token() {
    let fixture = Fixture::locked();
    let response = fixture.ask(preflight(Some("tauri://localhost"))).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn a_foreign_host_is_answered_403_even_with_the_token() {
    let fixture = Fixture::locked();
    let request = Request::builder()
        .method(Method::POST)
        .uri(INTENT_PATH)
        .header(header::HOST, "evil.example:1421")
        .header(TOKEN_HEADER, TOKEN)
        .body(Body::from(SHOW_LIST))
        .expect("the request is well formed");
    let response = fixture.ask(request).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(fixture.seen().is_empty());
}

#[tokio::test]
async fn a_foreign_origin_is_answered_403_even_with_the_token() {
    let (response, reached) = locked_intent(&[
        (header::ORIGIN, "https://evil.example"),
        (token_header(), TOKEN),
    ])
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(reached, 0);
}

#[tokio::test]
async fn a_foreign_host_with_no_token_is_answered_403_not_401() {
    let fixture = Fixture::locked();
    let request = Request::builder()
        .uri(VIEWS_PATH)
        .header(header::HOST, "evil.example:1421")
        .body(Body::empty())
        .expect("the request is well formed");
    assert_eq!(fixture.ask(request).await.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_401_carries_the_security_headers() {
    let (response, _) = locked_intent(&[]).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_security_headers(&response);
}

#[tokio::test]
async fn a_401_to_an_allowed_origin_names_that_origin() {
    let (response, _) = locked_intent(&[(header::ORIGIN, "tauri://localhost")]).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        header_of(&response, &header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some("tauri://localhost")
    );
}

#[tokio::test]
async fn a_served_file_needs_no_token() {
    let outer = screens("http-static-locked");
    let fixture = Fixture::shaped(true, Some(outer.join("screens")), |protocol| {
        protocol.locked(TOKEN)
    });
    let response = fixture.ask(get("/index.html")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(bytes_of(response).await, b"<!doctype html><p>cards</p>");
}

#[tokio::test]
async fn a_path_nothing_serves_is_answered_404_with_no_token() {
    let fixture = Fixture::locked();
    assert_not_found(fixture.ask(get("/no/such/thing")).await).await;
}

// What the protocol tells its watch.

/// A protocol that keeps everything it tells its watch.
fn watched() -> (Fixture, Arc<Mutex<Vec<Told>>>) {
    let told: Arc<Mutex<Vec<Told>>> = Arc::default();
    let keep = Arc::clone(&told);
    let fixture = Fixture::shaped(true, None, |protocol| {
        protocol.watched(Arc::new(move |seen| {
            keep.lock().expect("no test panics holding this").push(seen);
        }))
    });
    (fixture, told)
}

fn told_so_far(told: &Arc<Mutex<Vec<Told>>>) -> Vec<Told> {
    told.lock().expect("no test panics holding this").clone()
}

#[tokio::test]
async fn a_request_served_is_told_with_its_method_path_and_status_and_no_query_string() {
    let (fixture, told) = watched();
    let request = to(Method::POST, "/intent?secret=1")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(SHOW_LIST))
        .expect("a request");
    assert_eq!(fixture.ask(request).await.status(), StatusCode::ACCEPTED);
    let told = told_so_far(&told);
    assert_eq!(told.len(), 1, "{told:?}");
    let Told::Served {
        method,
        path,
        status,
        ..
    } = &told[0]
    else {
        panic!("expected a served request, got {told:?}");
    };
    assert_eq!(
        (method.as_str(), path.as_str(), *status),
        ("POST", "/intent", 202)
    );
}

#[tokio::test]
async fn a_request_the_guard_refuses_is_told_with_its_status() {
    let (fixture, told) = watched();
    let request = Request::builder()
        .method(Method::GET)
        .uri("/views")
        .header(header::HOST, "evil.example")
        .body(Body::empty())
        .expect("a request");
    assert_eq!(fixture.ask(request).await.status(), StatusCode::FORBIDDEN);
    assert!(
        matches!(told_so_far(&told)[..], [Told::Served { status: 403, .. }]),
        "{:?}",
        told_so_far(&told)
    );
}

#[tokio::test]
async fn a_stream_that_opens_and_closes_is_told_with_its_screen_and_the_count() {
    let (fixture, told) = watched();
    let first = fixture.ask(get("/views?screen=s1")).await;
    let second = fixture.ask(get(VIEWS_PATH)).await;
    drop(first);
    drop(second);
    let streams: Vec<Told> = told_so_far(&told)
        .into_iter()
        .filter(|seen| !matches!(seen, Told::Served { .. }))
        .collect();
    assert_eq!(
        streams,
        vec![
            Told::Opened {
                screen: Some(String::from("s1")),
                open: 1
            },
            Told::Opened {
                screen: None,
                open: 2
            },
            Told::Closed {
                screen: Some(String::from("s1")),
                open: 1
            },
            Told::Closed {
                screen: None,
                open: 0
            },
        ]
    );
}

#[tokio::test]
async fn a_stream_refused_for_too_many_is_told() {
    let (fixture, told) = watched();
    let _open = open_the_most_streams(&fixture).await;
    let refused = fixture.ask(get(VIEWS_PATH)).await;
    assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(told_so_far(&told).contains(&Told::Full));
}
