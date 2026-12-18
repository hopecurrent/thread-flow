// SPDX-License-Identifier: LicenseRef-Proprietary
//! thread-flow's app shell: one process that links the core, wires its
//! ports through the composition root, and shows the screens in the
//! system's web view. The screens reach the core
//! through two of Tauri's commands, `intent` and `views`, which carry the
//! core's door as the hub carries it over HTTP: an intent is checked at the
//! door and handed on, and the views come back on a channel, each to the
//! screen it answers (`CORE-door`, `CORE-screen`, `CORE-transport`). The
//! shell holds no rule.
//!
//! What one system alone has is in `one_system`, and nowhere else: among
//! it, where a phone or tablet starts the shell, and that the core does not
//! run there (`design/seams/screens.md`, "On a phone or tablet").
//!
//! When the core cannot start, the window shows the shell's own page with
//! the reason (`waiting`), since there are then no screens to show.
//!
//! With `THREAD_FLOW_DUMP=1`, the screens dump each page they draw through
//! two more commands, `dumping` and `dump`, into the data folder's `dumps/`,
//! so a session can read what the window showed.
#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::panic,
        reason = "a unit test fails loudly; the deny covers the shipped build and this allow is only in the test build (ADR 0016)"
    )
)]

pub mod local;
pub mod locate;
pub mod login;
pub mod notify;
pub mod one_system;
pub mod waiting;

use notify::ShellNotify;
use std::collections::HashMap;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use tauri::ipc::Channel;
use thread_flow_protocol::parse_intent;
use thread_flow_server::args::{self, Asked, Options};
use thread_flow_server::dump::{Dump, Dumps};
use thread_flow_server::http::{Seen, screen_name};
use thread_flow_server::log::FileSlot;
use thread_flow_server::run::{self, Door};
use thread_flow_system::{Heard, StopRequests};
use tokio::sync::broadcast::error::RecvError;

/// What a screen that fell behind the views is sent in place of those it
/// missed: something changed, so it asks for its view again.
pub const CATCH_UP: &str = "{\"kind\":\"changed\"}";

/// The shell's hold on the core: its door, and the one stream of views each
/// window has open, so a page that loads again replaces its stream.
pub struct Shell {
    door: Arc<Door>,
    streams: Mutex<HashMap<String, tokio::task::AbortHandle>>,
    dumps: Option<Dumps>,
}

/// Whether `THREAD_FLOW_DUMP`'s word turns dumping on.
#[must_use]
pub fn dumping_on(word: Option<&str>) -> bool {
    matches!(word, Some("1" | "true"))
}

/// Whether the screens dump what they draw.
#[tauri::command]
fn dumping(shell: tauri::State<'_, Shell>) -> bool {
    shell.dumps.is_some()
}

/// Keeps one page a screen drew, with the view that drew it; nothing when
/// dumping is off.
#[tauri::command]
fn dump(
    shell: tauri::State<'_, Shell>,
    why: String,
    html: String,
    view: Option<String>,
) -> Result<(), String> {
    let Some(dumps) = &shell.dumps else {
        return Ok(());
    };
    dumps
        .keep(&Dump { why, html, view })
        .map(drop)
        .map_err(|err| format!("the dump could not be kept: {err}"))
}

/// Whether a view addressed to `to` goes to the screen `me`: one addressed
/// to none goes to every screen (`CORE-screen`).
#[must_use]
pub fn goes_to(to: Option<&str>, me: Option<&str>) -> bool {
    to.is_none() || to == me
}

/// Takes one intent from a screen, as JSON, checks it at the door, and
/// hands it to the core. The answer comes later, as a view.
#[tauri::command]
fn intent(
    shell: tauri::State<'_, Shell>,
    intent: String,
    screen: Option<String>,
) -> Result<(), String> {
    let intent = parse_intent(intent.as_bytes()).map_err(|failed| failed.text)?;
    if shell.door.send(intent, screen_name(screen.as_deref())) {
        Ok(())
    } else {
        Err(String::from("the core is stopping"))
    }
}

/// Opens the stream of views for one screen of `window`: from now on each
/// view for that screen, or for every screen, goes down `channel` as its
/// JSON. A second stream from the same window ends the first.
#[tauri::command]
fn views<R: tauri::Runtime>(
    shell: tauri::State<'_, Shell>,
    window: tauri::Window<R>,
    screen: Option<String>,
    channel: Channel<String>,
) {
    let me = screen_name(screen.as_deref());
    let mut views = shell.door.views();
    let tell = me.clone();
    let task = shell.door.runtime().spawn(async move {
        loop {
            let view = match views.recv().await {
                Ok(sent) if goes_to(sent.screen.as_deref(), me.as_deref()) => sent.view.to_string(),
                Ok(_) => continue,
                Err(RecvError::Lagged(_)) => String::from(CATCH_UP),
                Err(RecvError::Closed) => break,
            };
            if channel.send(view).is_err() {
                break;
            }
        }
    });
    let mut streams = shell.streams.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(before) = streams.insert(window.label().to_owned(), task.abort_handle()) {
        before.abort();
        run::log_seen(&Seen::Closed {
            screen: None,
            open: streams.len().saturating_sub(1),
        });
    }
    run::log_seen(&Seen::Opened {
        screen: tell,
        open: streams.len(),
    });
}

/// The core's options from the environment and where the shell runs.
fn options() -> Result<Options, String> {
    let env = |name: &str| std::env::var(name).ok();
    let words = locate::core_args(
        &env,
        std::env::current_exe().ok().as_deref(),
        Path::new(env!("CARGO_MANIFEST_DIR")),
        &|path| path.exists(),
    );
    match args::read(&words, &env)? {
        Asked::Run(options) => {
            let mut options = *options;
            // With no model named, start on a local one: setup should not ask
            // for a key before the person has seen the app work.
            if options.model.is_none() {
                options.model = local::detect();
            }
            // The core is in this process: no listener, so no token on disk.
            options.token = Some(run::new_token()?);
            Ok(options)
        }
        Asked::Help | Asked::Version => Err(String::from("the shell asked the core for no run")),
    }
}

/// Starts the core, opens the window on the screens, and runs until the
/// window closes; then the core stops. When the core cannot start, or does
/// not run on this device (`one_system::CORE`), the window shows why. A
/// shell that cannot show either page prints why and ends with a failure
/// status. A desktop calls this from `main.rs`, a phone or tablet through
/// `one_system::phone::start`.
pub fn run() -> ExitCode {
    let path = one_system::take_the_persons_path();
    let file = FileSlot::default();
    let here = match one_system::CORE {
        one_system::Core::InTheShell => Ok(()),
        one_system::Core::NotOnThisDevice => Err(String::from(one_system::Core::NOT_HERE)),
    };
    let opened = here.and_then(|()| options()).and_then(|options| {
        let lines = run::subscriber_of(&run::plan(&options), std::io::stderr, file.clone());
        if tracing::subscriber::set_global_default(lines).is_err() {
            tracing::debug!("the log was set up already");
        }
        tracing::debug!(
            event = "shell.path",
            file = file!(),
            line = line!(),
            persons_path = ?path,
        );
        log_what_this_system_lacks();
        let notify = ShellNotify::new();
        let door = run::open_with(&options, &file, Box::new(notify.clone()))?;
        let dumps = if dumping_on(std::env::var("THREAD_FLOW_DUMP").ok().as_deref()) {
            Some(Dumps::open(&options.data).map_err(|err| format!("the dumps' folder: {err}"))?)
        } else {
            None
        };
        Ok((door, dumps, notify))
    });
    let context = tauri::generate_context!();
    let shown = match opened {
        Ok((door, dumps, notify)) => show_screens(Arc::new(door), dumps, &notify, context),
        Err(why) => show_why(&why, context),
    };
    match shown {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("thread-flow: {why}");
            ExitCode::FAILURE
        }
    }
}

/// Says at start, once, what this build on this system cannot do that the
/// person would otherwise meet only as a silence or a refusal: notices the
/// device may drop, and card scripts the core refuses for want of a sandbox
/// (`one_system`).
fn log_what_this_system_lacks() {
    let shown_as = one_system::notices_shown_as();
    if shown_as.may_be_dropped() {
        tracing::warn!(
            event = "shell.notices_may_be_dropped",
            file = file!(),
            line = line!(),
            shown_as = ?shown_as,
        );
    } else {
        tracing::info!(
            event = "shell.notices",
            file = file!(),
            line = line!(),
            shown_as = ?shown_as,
        );
    }
    if one_system::SCRIPT_SANDBOX != one_system::ScriptSandbox::Runtime {
        tracing::warn!(
            event = "shell.scripts_refused",
            file = file!(),
            line = line!(),
            sandbox = ?one_system::SCRIPT_SANDBOX,
        );
    }
}

/// `builder` with the core behind `door` in its state, the two commands
/// that carry the door, and the two that dump: what the app runs with, and
/// what a test drives through Tauri's own IPC.
pub fn wire<R: tauri::Runtime>(
    builder: tauri::Builder<R>,
    door: Arc<Door>,
    dumps: Option<Dumps>,
) -> tauri::Builder<R> {
    builder
        .manage(Shell {
            door,
            streams: Mutex::new(HashMap::new()),
            dumps,
        })
        .invoke_handler(tauri::generate_handler![intent, views, dumping, dump])
}

/// The window on the screens, over the core behind `door`, whose
/// notifications `notify` shows on the device once the app is up.
fn show_screens(
    door: Arc<Door>,
    dumps: Option<Dumps>,
    notify: &ShellNotify,
    context: tauri::Context,
) -> Result<(), String> {
    let closing = Arc::clone(&door);
    let stopping = Arc::clone(&door);
    let notify = notify.clone();
    wire(tauri::Builder::default(), door, dumps)
        .plugin(notify::plugin())
        .setup(move |app| {
            notify.attach(app.handle());
            end_when_asked_to_stop(&stopping, app.handle().clone());
            tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Thread Flow")
            .inner_size(1280.0, 800.0)
            .min_inner_size(360.0, 480.0)
            .build()?;
            Ok(())
        })
        .build(context)
        .map_err(|err| format!("the shell could not start: {err}"))?
        .run(move |_app, event| {
            if let tauri::RunEvent::Exit = event {
                closing.close();
            }
        });
    Ok(())
}

/// Ends the app as closing its window does, so the core stops with it, once
/// this program is asked to stop, by any request the system sends a program
/// to stop (`thread_flow_system::asked_to_stop`; decision 0025, point 2).
///
/// The core's stop may take up to ten seconds (`WEAVE-stop`); a second
/// request in that time ends the program at once, with a failure status,
/// since the core did not finish its stop. Each request is logged. One
/// listener hears both, so no request is lost between them.
///
/// When the system does not let the program listen, or passes no more
/// requests on, the log says so and the app runs on: it then stops only
/// when its window closes.
fn end_when_asked_to_stop(door: &Door, app: tauri::AppHandle) {
    door.runtime().spawn(async move {
        let Some(mut requests) = listening() else {
            return;
        };
        if !asked(&mut requests, 1).await {
            return;
        }
        app.exit(0);
        if asked(&mut requests, 2).await {
            std::process::exit(1);
        }
    });
}

/// Waits for the next request to stop, logs it as the request `count`, and
/// says whether one came; when listening ended instead, logs that once and
/// says no.
async fn asked(requests: &mut StopRequests, count: u8) -> bool {
    match requests.next().await {
        Heard::AskedToStop => {
            if count == 1 {
                tracing::info!(
                    event = "shell.asked_to_stop",
                    file = file!(),
                    line = line!(),
                    request = count,
                );
            } else {
                tracing::warn!(
                    event = "shell.asked_to_stop",
                    file = file!(),
                    line = line!(),
                    request = count,
                );
            }
            true
        }
        Heard::ListeningEnded => {
            tracing::warn!(
                event = "shell.stop_listening_ended",
                file = file!(),
                line = line!(),
                request = count,
            );
            false
        }
    }
}

/// The requests to stop this program, heard from now on; nothing, and a log
/// line, when the system does not let the program listen.
fn listening() -> Option<StopRequests> {
    thread_flow_system::asked_to_stop()
        .inspect_err(|err| {
            tracing::warn!(
                event = "shell.stop_unheard",
                file = file!(),
                line = line!(),
                error = %err,
            );
        })
        .ok()
}

/// The window on the shell's own page, saying why the core did not start.
fn show_why(why: &str, context: tauri::Context) -> Result<(), String> {
    eprintln!("thread-flow: the core could not start: {why}");
    let words = waiting::words().map_err(|err| format!("the page's words: {err}"))?;
    // Any free port on this device alone: the page holds no secret.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|err| format!("the shell's own page: {err}"))?;
    let port = listener
        .local_addr()
        .map_err(|err| format!("the shell's own page's address: {err}"))?
        .port();
    let shown = waiting::page(why, &words);
    thread::spawn(move || {
        waiting::serve(&listener, &shown, &|what| tracing::info!("{what}"));
    });
    tauri::Builder::default()
        .setup(move |app| {
            let own: tauri::Url = format!("http://127.0.0.1:{port}/").parse()?;
            tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::External(own))
                .title("Thread Flow")
                .inner_size(800.0, 600.0)
                .build()?;
            Ok(())
        })
        .run(context)
        .map_err(|err| format!("the shell could not start: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_turns_dumping_on() {
        assert!(dumping_on(Some("1")));
    }

    #[test]
    fn true_turns_dumping_on() {
        assert!(dumping_on(Some("true")));
    }

    #[test]
    fn no_word_leaves_dumping_off() {
        assert!(!dumping_on(None));
    }

    #[test]
    fn another_word_leaves_dumping_off() {
        assert!(!dumping_on(Some("yes please")));
    }

    #[test]
    fn a_view_for_every_screen_goes_to_each() {
        assert!(goes_to(None, Some("page-1")));
    }

    #[test]
    fn a_view_for_one_screen_goes_to_it() {
        assert!(goes_to(Some("page-1"), Some("page-1")));
    }

    #[test]
    fn a_view_for_one_screen_skips_another() {
        assert!(!goes_to(Some("page-1"), Some("page-2")));
    }

    #[test]
    fn the_catch_up_is_the_core_s_changed_view() {
        let view: serde_json::Value = serde_json::from_str(CATCH_UP).expect("JSON");
        assert_eq!(view["kind"], "changed");
    }
}
