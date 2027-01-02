// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The shell's two commands through Tauri's own IPC, on Tauri's mock
//! runtime, over a real core in this process: what a screen sends by
//! `intent`, and what its window hears on the channel it opened by `views`.
//! The channel's messages are taken where Tauri would hand them to the page.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{App, WebviewWindow, WebviewWindowBuilder};
use thread_flow_server::args::Options;
use thread_flow_server::dump::{DUMP_FOLDER, Dumps};
use thread_flow_server::log::FileSlot;
use thread_flow_server::run::{self, Door};
use thread_flow_shell_lib::wire;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// What each window heard on its channel, as (window, view).
type Heard = Arc<Mutex<Vec<(String, Value)>>>;

/// A fresh, empty folder for one test.
fn scratch(test: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    std::env::temp_dir().join(format!(
        "thread-flow-shell-{test}-{}-{nanos}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ))
}

/// The mock app over a real core, and what its windows hear.
fn app(test: &str) -> (App<MockRuntime>, Arc<Door>, Heard, PathBuf) {
    let folder = scratch(test);
    let mut options = Options::with_defaults(folder.join("data"));
    options.folder = Some(folder.join("work"));
    options.token = Some(String::from("a-shell-test-token-0123456789abcdef"));
    options.design_loop = Some(thread_flow_testkit::scaffold::design_loop_place(
        &folder.join("a-place-that-holds-the-weave"),
    ));
    let door = Arc::new(run::open(&options, &FileSlot::default()).expect("the core opens"));
    let heard: Heard = Arc::default();
    let keep = Arc::clone(&heard);
    let builder = mock_builder().channel_interceptor(move |webview, _, _, body| {
        if let InvokeResponseBody::Json(text) = body {
            let view: String = serde_json::from_str(text).expect("a view goes as a string");
            let view: Value = serde_json::from_str(&view).expect("a view is JSON");
            keep.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((webview.label().to_owned(), view));
        }
        true
    });
    let dumps = Dumps::open(&folder.join("data")).expect("the dumps open");
    let app = wire(builder, Arc::clone(&door), Some(dumps))
        .build(mock_context(tauri::test::noop_assets()))
        .expect("the mock app builds");
    (app, door, heard, folder)
}

fn window(app: &App<MockRuntime>, label: &str) -> WebviewWindow<MockRuntime> {
    WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::default())
        .build()
        .expect("the window opens")
}

/// Calls `command` from `window` with `args`, as the screens' `invoke` does.
fn call(
    window: &WebviewWindow<MockRuntime>,
    command: &str,
    args: Value,
) -> Result<InvokeResponseBody, Value> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: command.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            // The window's own address, which is the app's own on every
            // system (`tauri://localhost` on a Mac, `http://tauri.localhost`
            // on Windows).
            url: window.url().expect("the window has an address"),
            body: InvokeBody::Json(args),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: INVOKE_KEY.into(),
        },
    )
}

fn listen(window: &WebviewWindow<MockRuntime>, screen: &str, channel: u32) {
    call(
        window,
        "views",
        json!({ "screen": screen, "channel": format!("__CHANNEL__:{channel}") }),
    )
    .expect("the stream opens");
}

fn send(window: &WebviewWindow<MockRuntime>, intent: &Value, screen: &str) -> Result<(), Value> {
    call(
        window,
        "intent",
        json!({ "intent": intent.to_string(), "screen": screen }),
    )
    .map(drop)
}

fn show_list() -> Value {
    json!({ "kind": "show", "view": { "kind": "list" } })
}

/// The first view of `kind` that `window` heard, waiting a few seconds at most.
fn heard_by(heard: &Heard, window: &str, kind: &str) -> Value {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let found = heard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(by, view)| by == window && view["kind"] == kind)
            .map(|(_, view)| view.clone());
        if let Some(view) = found {
            return view;
        }
        assert!(Instant::now() < until, "{window} heard no {kind} view");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Every view of `kind` that `window` heard so far.
fn count(heard: &Heard, window: &str, kind: &str) -> usize {
    heard
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|(by, view)| by == window && view["kind"] == kind)
        .count()
}

#[test]
fn a_screen_that_asks_hears_its_view_on_its_channel() {
    let (app, door, heard, _) = app("ipc-show");
    let main = window(&app, "main");
    listen(&main, "page-1", 1);
    send(&main, &show_list(), "page-1").expect("the intent is taken");
    let view = heard_by(&heard, "main", "list");
    assert_eq!(view["cards"], json!([]));
    door.close();
}

#[test]
fn a_new_card_made_through_the_commands_is_on_the_list() {
    let (app, door, heard, _) = app("ipc-new-card");
    let main = window(&app, "main");
    listen(&main, "page-1", 1);
    let new = json!({
        "kind": "new-card",
        "what": "Water the plants",
        "doer": "person",
        "waits_on": [],
        "request": "ipc-1",
    });
    send(&main, &new, "page-1").expect("the intent is taken");
    let went = heard_by(&heard, "main", "go");
    assert_eq!(went["view"]["number"], 0);
    send(&main, &show_list(), "page-1").expect("the intent is taken");
    let view = heard_by(&heard, "main", "list");
    assert_eq!(view["cards"][0]["what"], "Water the plants");
    door.close();
}

#[test]
fn an_intent_the_door_refuses_is_an_error_with_its_reason() {
    let (app, door, _heard, _) = app("ipc-refused");
    let main = window(&app, "main");
    let refused = send(&main, &json!({ "kind": "no-such-intent" }), "page-1");
    assert!(refused.is_err_and(|why| {
        why.as_str()
            .is_some_and(|why| why.contains("no-such-intent"))
    }));
    door.close();
}

#[test]
fn an_answer_for_one_screen_does_not_reach_another_window() {
    let (app, door, heard, _) = app("ipc-screens");
    let main = window(&app, "main");
    let other = window(&app, "other");
    listen(&main, "page-1", 1);
    listen(&other, "page-2", 2);
    send(&other, &show_list(), "page-2").expect("the intent is taken");
    heard_by(&heard, "other", "list");
    assert_eq!(count(&heard, "main", "list"), 0);
    door.close();
}

#[test]
fn a_page_that_opens_its_stream_again_hears_each_view_once() {
    let (app, door, heard, _) = app("ipc-reload");
    let main = window(&app, "main");
    listen(&main, "page-1", 1);
    listen(&main, "page-1", 2);
    send(&main, &show_list(), "page-1").expect("the intent is taken");
    heard_by(&heard, "main", "list");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(count(&heard, "main", "list"), 1);
    door.close();
}

#[test]
fn the_screens_learn_that_dumping_is_on() {
    let (app, door, _heard, _) = app("ipc-dumping");
    let main = window(&app, "main");
    let on = call(&main, "dumping", json!({})).expect("the answer");
    assert!(on.deserialize::<bool>().expect("a bool"));
    door.close();
}

#[test]
fn a_page_a_screen_dumps_is_kept_with_its_view() {
    let (app, door, _heard, folder) = app("ipc-dump");
    let main = window(&app, "main");
    call(
        &main,
        "dump",
        json!({ "why": "draw", "html": "<p>drawn</p>", "view": "{\"kind\":\"list\"}" }),
    )
    .expect("the dump is kept");
    let kept = std::fs::read_to_string(folder.join("data").join(DUMP_FOLDER).join("000001.html"));
    assert_eq!(kept.expect("the html"), "<p>drawn</p>");
    door.close();
}
