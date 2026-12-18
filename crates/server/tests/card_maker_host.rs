// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The card maker against the real model host: the core over its fakes, and
//! the program's model host with rig's inner loop, with a practice script
//! that calls the card maker's tools. It shows the whole path (a say, a run
//! named `draft-N`, rig's loop, each tool as a question to the core, the
//! session) with no model provider. Ported from the test that drove the
//! Node host, Nov 23, 2026.

#[path = "../../service/tests/common/mod.rs"]
mod common;
#[path = "common/replay.rs"]
mod replay;
#[path = "../../service/tests/common/card_maker_support.rs"]
mod support;

use common::{DATA, FOLDER, SharedStore};
use replay::{text, tool};
use serde_json::json;
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use thread_flow_domain::entry::Change;
use thread_flow_ports::Files;
use thread_flow_ports::host::FromHost;
use thread_flow_protocol::{CardView, DoerPick, Intent, LineWriter, StateName, View, ViewRef, Who};
use thread_flow_server::inner::fake::Step;
use thread_flow_server::model_host::InProcessHost;
use thread_flow_service::core::{Core, Event};
use thread_flow_service::doer_sources::PersonDoers;
use thread_flow_service::fakes::MemoryFiles;
use thread_flow_service::sessions;

const WAIT: Duration = Duration::from_secs(30);

struct Live {
    core: Core,
    files: MemoryFiles,
    store: SharedStore,
    records: mpsc::Receiver<FromHost>,
    next: u64,
    // Last, so the core lets go of the host before the runtime stops.
    _runtime: tokio::runtime::Runtime,
}

fn live(steps: Vec<Step>) -> Live {
    live_over(replay::loop_for(&steps))
}

/// A live core whose card maker runs `ours`.
fn live_over(ours: thread_flow_server::inner::ours::Ours) -> Live {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime");
    let (tell, records) = mpsc::channel();
    let tell = Mutex::new(tell);
    let host = InProcessHost::start(
        runtime.handle().clone(),
        Arc::new(ours),
        Arc::new(move |record| {
            tell.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .send(record)
                .is_ok()
        }),
    );
    let store = SharedStore::new();
    let files = MemoryFiles::new();
    let ports = support::ports(
        &store,
        &files,
        Box::new(host),
        vec![Box::new(PersonDoers::new())],
    );
    let mut settings = common::settings();
    settings.model = Some(replay::model());
    let mut live = Live {
        core: Core::new(ports, settings),
        files,
        store,
        records,
        next: 0,
        _runtime: runtime,
    };
    // The host's first message is its ready.
    live.pump_until(|_| true);
    live
}

impl Live {
    fn intent(&mut self, intent: Intent) -> Vec<View> {
        self.core.handle(Event::Intent(intent))
    }

    fn card(&mut self, number: u64) -> CardView {
        support::card_view(&mut self.core, number)
    }

    /// Hands the core the host's messages until `done` holds of the core.
    fn pump_until(&mut self, done: impl Fn(&mut Live) -> bool) {
        let end = Instant::now() + WAIT;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let record = self
                .records
                .recv_timeout(left)
                .expect("the host spoke in time");
            self.core.handle(Event::Host(record));
            if done(self) {
                return;
            }
        }
    }

    /// Hands the core the host's messages until `done` holds, and gives every
    /// view the core showed meanwhile.
    fn views_until(&mut self, done: impl Fn(&mut Live) -> bool) -> Vec<View> {
        let end = Instant::now() + WAIT;
        let mut views = Vec::new();
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let record = self
                .records
                .recv_timeout(left)
                .expect("the host spoke in time");
            views.extend(self.core.handle(Event::Host(record)));
            if done(self) {
                return views;
            }
        }
    }

    fn say(&mut self, card: Option<u64>, text: &str) -> u64 {
        self.next += 1;
        let views = self.intent(Intent::Say {
            card,
            text: text.to_owned(),
            request: format!("k{}", self.next),
        });
        match views.first() {
            Some(View::Go {
                view: ViewRef::Card { number },
            }) => *number,
            other => panic!("a say goes to the card, not {other:?}"),
        }
    }
}

#[test]
fn a_say_runs_the_card_maker_through_the_real_host_and_it_drafts_and_asks() {
    let mut live = live(vec![
        tool(
            "draft",
            json!({
                "title": "Invite sixty guests",
                "brief": "Tell them the date and the room.",
                "needs": ["write text"],
            }),
        ),
        tool("ask", json!({"question": "Which day is the gathering?"})),
    ]);
    let card = live.say(None, "ask everyone to come to the gathering");
    live.pump_until(|live| !live.card(card).draft.is_some_and(|d| d.thinking));

    let view = live.card(card);
    assert_eq!(view.state, StateName::Draft);
    assert_eq!(view.what, "Invite sixty guests");
    assert_eq!(view.brief, "Tell them the date and the room.");
    assert_eq!(view.needs, vec![String::from("write text")]);
    let draft = view.draft.expect("a draft");
    assert_eq!(draft.asking.as_deref(), Some("Which day is the gathering?"));
    assert!(!draft.ready);
    assert_eq!(draft.suggestion.doer, Who::Person);

    // The conversation is the card's session: the person's words, then the
    // card maker's calls, then the results.
    let writers: Vec<LineWriter> = view.log.iter().map(|l| l.writer).collect();
    assert_eq!(writers[0], LineWriter::Person);
    assert_eq!(view.log[0].text, "ask everyone to come to the gathering");
    assert!(view.log.iter().any(|l| l.text.starts_with("draft ")));
    assert!(view.log.iter().any(|l| l.text.starts_with("ask ")));
    let entries = sessions::entries(&live.files, Path::new(DATA), card).expect("the session reads");
    assert_eq!(entries[0]["type"], "session");
    assert!(entries.len() >= 5);
    // The tools wrote the person's own entries on the draft, and each of
    // the card maker's two requests wrote what it used.
    let changes = live.store.changes();
    let uses = changes
        .iter()
        .filter(|change| matches!(change, Change::Use { .. }))
        .count();
    assert_eq!((changes.len() - uses, uses), (4, 2));

    // Agreeing the read-back makes the card a request for the person.
    live.intent(Intent::PickDoer {
        card,
        doer: DoerPick::Person,
    });
    live.intent(Intent::AddDraft { card });
    let view = live.card(card);
    assert_eq!(view.state, StateName::Requested);
    assert_eq!(view.doer, Who::Person);
    assert!(view.draft.is_none());
}

#[test]
fn the_person_answers_and_the_card_maker_goes_on_from_the_session_and_says_ready() {
    let mut live = live(vec![
        tool("draft", json!({"brief": "the brief"})),
        tool("ready", json!({})),
        text("That is the card."),
        // The session continues, so the maker takes its turns again.
        tool("draft", json!({"brief": "the brief"})),
        tool("ready", json!({})),
        text("That is the card."),
    ]);
    let card = live.say(None, "book the hall");
    live.pump_until(|live| !live.card(card).draft.is_some_and(|d| d.thinking));
    assert!(live.card(card).draft.expect("a draft").ready);
    // Saying more continues the same conversation, with the session as history.
    live.say(Some(card), "it is for sixty");
    assert!(live.card(card).draft.expect("a draft").thinking);
    live.pump_until(|live| !live.card(card).draft.is_some_and(|d| d.thinking));
    let view = live.card(card);
    let said: Vec<&str> = view
        .log
        .iter()
        .filter(|l| l.writer == LineWriter::Person)
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(said, vec!["book the hall", "it is for sixty"]);
    assert!(view.log.iter().any(|l| l.text == "That is the card."));
    assert!(view.draft.expect("a draft").ready);
}

#[test]
fn a_say_lets_the_card_maker_read_the_working_folder_before_it_drafts() {
    let mut live = live(vec![
        tool("read", json!({"path": "notes.md"})),
        tool(
            "draft",
            json!({
                "title": "Book the hall",
                "brief": "The note says the hall is free.",
            }),
        ),
        text("That is the card."),
    ]);
    let path = Path::new(FOLDER).join("notes.md");
    live.files
        .write(&path, b"the hall is free")
        .expect("the file");
    let card = live.say(None, "book the hall");
    live.pump_until(|live| !live.card(card).draft.is_some_and(|d| d.thinking));
    let view = live.card(card);
    assert_eq!(view.what, "Book the hall");
    assert_eq!(view.brief, "The note says the hall is free.");
    let texts: Vec<&str> = view.log.iter().map(|l| l.text.as_str()).collect();
    assert!(
        texts.iter().any(|text| text.trim() == "the hall is free"),
        "{texts:?}"
    );
}

/// A card maker that looks round the folder for every request it may make is
/// offered, on its last, only the tools that end its work; when it still ends
/// with words alone, neither asking nor drafting, the person is told
/// (`CORE-maker-last`).
#[test]
fn a_wandering_card_maker_is_offered_only_its_ending_tools_last_and_the_person_is_told() {
    let steps: Vec<Step> = std::iter::repeat_n(tool("ls", json!({"path": "."})), 11)
        .chain([text("I looked round the folder.")])
        .collect();
    let (ours, wire) = replay::ours_and_wire(&steps, replay::reply);
    let mut live = live_over(ours);
    let card = live.say(None, "book the hall");

    let views = live.views_until(|live| !live.card(card).draft.is_some_and(|d| d.thinking));

    let mut offered = wire.tools();
    let mut last = offered.pop().expect("a last request");
    last.sort();
    assert_eq!(
        (offered.len(), last),
        (
            11,
            vec![
                String::from("ask"),
                String::from("draft"),
                String::from("ready")
            ]
        )
    );
    assert_eq!(offered[0].len(), 8);
    assert!(views.iter().any(|view| matches!(
        view,
        View::Failed(failed) if failed.error == thread_flow_protocol::ErrorKind::DraftUnfinished
    )));
}
