// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Three turns with the card maker character, on a real model served by
//! Ollama on this device: the core, the model host and its loop, the model
//! door, and this repository as the working folder. There is no app, no port,
//! no stol and no key.
//!
//! What the model says is its own, so the test asks only what a person must
//! get whatever the model did on the way: every one of the three turns ends
//! its run `done`, the person can read a reply after each, and one card's
//! session carries all three turns, so the later ones are said with the
//! earlier ones in view (`RUN-context`, `specs/11-weaves.md` section 2.9).
//!
//! The test is ignored, since it needs a GPU and a pulled model:
//!
//! ```sh
//! cargo test -p thread-flow-server --test three_turns -- \
//!   --ignored --test-threads 1 --nocapture
//! ```
//!
//! `THREAD_FLOW_OLLAMA_MODEL` names another model than [`MODEL`]. The model
//! must be pulled; a test that cannot reach it fails and says so.

#[path = "../../service/tests/common/mod.rs"]
mod common;
#[path = "common/mod.rs"]
mod device;
#[path = "common/replay.rs"]
mod replay;

use common::SharedStore;
use device::Scratch;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use thread_flow_inference::{Adapters, profiles};
use thread_flow_ports::host::{Ending, FromHost, Model};
use thread_flow_ports::{DoerId, DoerInfo};
use thread_flow_protocol::{
    ActionKind, CardView, Intent, LineWriter, Permission, RunState, View, ViewRef,
};
use thread_flow_server::disk::DiskFiles;
use thread_flow_server::inference::Over;
use thread_flow_server::inner::ours::Ours;
use thread_flow_server::model_host::InProcessHost;
use thread_flow_server::source::FolderSource;
use thread_flow_service::core::{Core, Event, Ports};
use thread_flow_service::fakes::{
    FakeDoers, FakeMail, FakeNotify, FakeProbe, FakeRunner, FixedClock,
};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::{runs, sessions};
use thread_flow_testkit::folder::FakeFolders;
use thread_flow_testkit::place::real_place;
use thread_flow_testkit::weave::FakeWeave;

/// The model asked when the environment names none.
const MODEL: &str = "gpt-oss:20b";

/// The longest one turn may take on this device.
const WAIT: Duration = Duration::from_secs(600);

/// The three things the person says, in order, on one card: what thread-flow
/// is, what weaves are, and how a character works.
const TURNS: [&str; 3] = [
    "do you know what threadflow is",
    "what are weaves?",
    "how does a character work?",
];

/// The draft the card maker is shown as sound: it offers the design loop,
/// which is the one weave the person's folder is known to have.
const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "why": "Turns a request to change code in a folder into a checked issue that says what to change and how to know it is done.",
  "start": "asked",
  "state": {
    "asked": { "move": [{ "completed": "written" }] },
    "written": { "why": "The issue is written.", "rests": "finished" }
  }
}"#;

const WEAVE: &str = "design-loop";

/// The model this run asks, as Ollama serves it to the app. Ollama is asked
/// that it holds the model, so a test that cannot reach it fails and says so.
async fn model() -> Model {
    let name = std::env::var("THREAD_FLOW_OLLAMA_MODEL").unwrap_or_else(|_| MODEL.to_owned());
    let shown = reqwest::Client::new()
        .post("http://127.0.0.1:11434/api/show")
        .body(serde_json::json!({ "model": name }).to_string())
        .send()
        .await
        .expect("Ollama answers on this device: start it, then run this again");
    assert!(
        shown.status().is_success(),
        "no model {name} here: pull it, then run this again"
    );
    Model {
        provider: String::from("ollama"),
        model: name,
    }
}

/// What one turn gave the person.
struct Turn {
    /// How the card maker's run ended.
    ending: Ending,
    /// What the person can read back: the character's own words, or, when
    /// the run ended by shaping the card, the question it asked or the brief
    /// it wrote.
    response: String,
}

/// The core, its host, and a real model behind the door, with the card maker
/// character on the person's card.
struct Table {
    core: Core,
    records: mpsc::Receiver<FromHost>,
    /// What the person was told went wrong.
    told: Vec<String>,
    data: Scratch,
    // Last, so the core lets go of the host before the runtime stops.
    _runtime: tokio::runtime::Runtime,
}

impl Table {
    fn open() -> Table {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("a runtime");
        let model = runtime.block_on(model());
        let wire = Arc::new(Over::new(reqwest::Client::new()));
        let hosts = profiles::all().expect("the built-in profiles read");
        let door = replay::door(Arc::new(Adapters::new(wire, hosts, BTreeMap::new())));
        let (tell, records) = mpsc::channel();
        let tell = Mutex::new(tell);
        let host = InProcessHost::start(
            runtime.handle().clone(),
            Arc::new(Ours::new(door)),
            Arc::new(move |record| tell.lock().expect("the lock").send(record).is_ok()),
        );
        let data = Scratch::new("three-turns");
        // The plain real place: on Windows a canonical path starts with a
        // verbatim prefix, and no path the model names is inside it.
        let folder = real_place(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .expect("the repository has a real place");
        let ports = Ports {
            store: Box::new(SharedStore::new()),
            clock: Box::new(FixedClock::at_the_first_build()),
            files: Box::new(DiskFiles),
            host: Box::new(host),
            source: Box::new(FolderSource::new(folder.clone())),
            runner: Box::new(FakeRunner::new()),
            forge: Box::new(FakeFolders::new()),
            doers: vec![Box::new(FakeDoers::new(vec![coder(), writer()]))],
            probe: Box::new(FakeProbe::new()),
            mail: Box::new(FakeMail::new()),
            notify: Box::new(FakeNotify::new()),
        };
        let mut settings = common::settings();
        settings.model = Some(model);
        settings.folder = folder;
        settings.data = data.path().to_path_buf();
        settings.permissions =
            Permissions::for_a_new_character().with(ActionKind::WriteEntry, Permission::Alone);
        let mut core = Core::new(ports, settings);
        core.set_weave(Box::new(FakeWeave::following(WRITTEN)));
        core.handle(Event::Intent(common::add_weave(
            WEAVE,
            "http://127.0.0.1:7733",
            None,
        )));
        // The host's first message is its ready.
        let ready = records.recv_timeout(WAIT).expect("the host is ready");
        core.handle(Event::Host(ready));
        Table {
            core,
            records,
            told: Vec::new(),
            data,
            _runtime: runtime,
        }
    }

    /// Says `text` as the person, on the card the first turn made, and waits
    /// for the card maker's run to settle. What the person can read back and
    /// how the run ended come back, with what it did on the way printed and
    /// as words for a failure.
    fn turn(&mut self, turn: usize, text: &str) -> (Turn, String) {
        let began = Instant::now();
        let before = self.entries().len();
        let views = self.core.handle(Event::Intent(Intent::Say {
            card: (turn > 0).then_some(0),
            text: text.to_owned(),
            request: format!("k{turn}"),
        }));
        self.hear(views);
        let mut ending = None;
        let mut card = self.card();
        while card.draft.as_ref().is_some_and(|draft| draft.thinking) {
            let left = WAIT.saturating_sub(began.elapsed());
            let record = self.records.recv_timeout(left).expect("the turn in time");
            if let FromHost::Settled {
                run, ending: how, ..
            } = &record
                && *run == runs::draft_id(0)
            {
                ending = Some(how.clone());
            }
            let views = self.core.handle(Event::Host(record));
            self.hear(views);
            card = self.card();
        }
        let response = self.response(before, &card);
        let did = format!(
            "\n turn {turn}: \"{text}\" ({}s)\n{}\ntold the person: {:?}\nended: {:?}\ncard: {:?}\nbrief: {}\nfirst: {:?}\ndraft: {:?}\nresponse: {response}\n",
            began.elapsed().as_secs(),
            self.steps(),
            self.told,
            ending,
            card.what,
            card.brief,
            card.first,
            card.draft,
        );
        println!("{did}");
        let done = Turn {
            ending: ending.expect("the card maker's run settled"),
            response,
        };
        (done, did)
    }

    /// What the person can read back after the entries past `before`: the
    /// character's own words in the card's session, or, when its run ended by
    /// shaping the card, the question it asked or the brief it wrote.
    fn response(&self, before: usize, card: &CardView) -> String {
        let said = self.words(before);
        if !said.trim().is_empty() {
            return said;
        }
        let asking = card
            .draft
            .as_ref()
            .and_then(|draft| draft.asking.clone())
            .unwrap_or_default();
        if !asking.trim().is_empty() {
            return asking;
        }
        card.brief.clone()
    }

    /// The words the card maker wrote into the card's session past `before`.
    fn words(&self, before: usize) -> String {
        self.entries()
            .into_iter()
            .skip(before)
            .filter_map(|entry| entry.get("message").cloned())
            .filter(|message| message["role"] == "assistant")
            .map(|message| words_of(&message))
            .collect::<Vec<String>>()
            .join("\n")
    }

    /// The card's session, oldest entry first.
    fn entries(&self) -> Vec<Value> {
        sessions::entries(&DiskFiles, self.data.path(), 0).expect("the session reads")
    }

    /// What the person said, in order, as the card's session keeps it.
    fn asked(&self) -> Vec<String> {
        self.entries()
            .into_iter()
            .filter(|entry| entry["writtenBy"] == sessions::THE_PERSON)
            .filter_map(|entry| entry.get("message").cloned())
            .map(|message| words_of(&message))
            .collect()
    }

    /// Each reply the character wrote, as the card's log shows it.
    fn replies(&mut self) -> usize {
        self.card()
            .log
            .iter()
            .filter(|line| line.writer == LineWriter::Character)
            .count()
    }

    fn hear(&mut self, views: Vec<View>) {
        let failed = views.into_iter().filter_map(|view| match view {
            View::Failed(failed) => Some(format!("{failed:?}")),
            _ => None,
        });
        self.told.extend(failed);
    }

    fn card(&mut self) -> CardView {
        let views = self.core.handle(Event::Intent(Intent::Show {
            view: ViewRef::Card { number: 0 },
        }));
        match views.into_iter().next() {
            Some(View::Card(card)) => *card,
            other => panic!("a card, not {other:?}"),
        }
    }

    /// Each thing the model said or called, a line each.
    fn steps(&self) -> String {
        self.entries()
            .iter()
            .map(|entry| &entry["message"])
            .filter(|message| message["role"] != "user")
            .filter_map(|message| message["content"].as_array())
            .flatten()
            .map(step)
            .collect::<Vec<String>>()
            .join("\n")
    }
}

/// The text of a message: the string it is, or the text parts it carries.
fn words_of(message: &Value) -> String {
    match message.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|part| part["type"] == "text")
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<&str>>()
            .join(""),
        _ => String::new(),
    }
}

/// One part of a message, cut to a line.
fn step(part: &Value) -> String {
    let words = match part["type"].as_str() {
        Some("toolCall") => format!("  call {} {}", part["name"], part["arguments"]),
        _ => format!("    {}", part["text"]),
    };
    words.chars().take(240).collect()
}

fn coder() -> DoerInfo {
    DoerInfo {
        who: DoerId::Character {
            name: String::from("Coder"),
            model: String::from("model"),
        },
        capabilities: vec![String::from("write code")],
        meets_every_need: false,
        free_now: true,
        cost: 1.0,
    }
}

fn writer() -> DoerInfo {
    DoerInfo {
        who: DoerId::Character {
            name: String::from("Writer"),
            model: String::from("model"),
        },
        capabilities: vec![String::from("write prose")],
        meets_every_need: false,
        free_now: true,
        cost: 1.0,
    }
}

/// Three turns on one card: each run ends `done`, the person can read a reply
/// after each, and the card's session keeps all three turns in order, so the
/// later turns are said with the earlier ones in view.
#[test]
#[ignore = "needs Ollama on this device, with the model pulled"]
fn three_turns_with_the_card_maker_keep_their_context() {
    let mut table = Table::open();
    for (turn, text) in TURNS.iter().enumerate() {
        let (got, did) = table.turn(turn, text);
        assert!(
            matches!(got.ending, Ending::Done { .. }),
            "turn {turn} did not end done: {did}"
        );
        assert!(
            !got.response.trim().is_empty(),
            "turn {turn} answered with nothing: {did}"
        );
        // The run was the card maker's alone: no character is at work on the
        // card once it settles.
        assert_eq!(table.card().run, RunState::Idle, "turn {turn}: {did}");
        assert!(did.contains("told the person: []"), "a failure: {did}");
    }

    // One card's session carries the three turns in the person's order, and
    // the character replied in it, so a later run reads the earlier ones.
    assert_eq!(
        table.asked(),
        TURNS.map(str::to_owned),
        "the session's words"
    );
    assert!(
        table.replies() >= TURNS.len(),
        "{} replies for {} turns",
        table.replies(),
        TURNS.len()
    );
}
