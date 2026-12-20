// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Making a card with a real model, served by Ollama on this device: the
//! core, the model host and its loop, the model door, and this repository as
//! the working folder. There is no app, no port, no stol, no key and no
//! cost. What the model does is its own, so a test says only what a person
//! must get whatever the model did on the way.
//!
//! ```sh
//! cargo nextest run -p thread-flow-server --test card_with_ollama \
//!   --run-ignored only --test-threads 1 --no-capture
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
use rstest::rstest;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use thread_flow_inference::{Adapters, profiles};
use thread_flow_ports::host::{FromHost, Model};
use thread_flow_ports::{DoerId, DoerInfo};
use thread_flow_protocol::{ActionKind, CardView, Intent, Permission, View, ViewRef};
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
use thread_flow_service::sessions;
use thread_flow_testkit::folder::FakeFolders;
use thread_flow_testkit::weave::FakeWeave;

/// The model asked when the environment names none.
const MODEL: &str = "gpt-oss:20b";

/// The tokens the model may hold. Ollama's own default is smaller than a
/// card maker's conversation, and it drops what does not fit without a word.
const CONTEXT: u32 = 40_960;

/// The longest one card may take on this device.
const WAIT: Duration = Duration::from_secs(600);

/// A wish that names a rule and not a file, so a model is drawn to look round
/// the folder before it writes the card. A card maker that only looks is
/// stopped at its bound with no card.
const A_REAL_WISH: &str = "we should find a way to do without the settings dialog. as a rule the \
    app has no configuration and no technical fields";

const WEAVE: &str = "design-loop";

const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "why": "Turns a request to change code in a folder into a checked issue that says what to change and how to know it is done.",
  "start": "asked",
  "state": {
    "asked": { "move": [{ "completed": "written" }] },
    "written": { "why": "The issue is written.", "rests": "finished" }
  }
}"#;

/// The model this run asks, with room for a whole conversation: a model of
/// the test's own, made from the one the environment names. Ollama keeps one
/// copy of the weights for both.
async fn model() -> Model {
    let from = std::env::var("THREAD_FLOW_OLLAMA_MODEL").unwrap_or_else(|_| MODEL.to_owned());
    let name = format!("thread-flow-test-{}", from.replace([':', '/'], "-"));
    let made = reqwest::Client::new()
        .post("http://127.0.0.1:11434/api/create")
        .body(
            json!({
                "model": name,
                "from": from,
                "parameters": {"num_ctx": CONTEXT},
                "stream": false,
            })
            .to_string(),
        )
        .send()
        .await
        .expect("Ollama answers on this device: start it, then run this again");
    let said = made.text().await.expect("Ollama's answer reads");
    assert!(said.contains("success"), "no model {from} here: {said}");
    Model {
        provider: String::from("ollama"),
        model: name,
    }
}

/// The core, the model host, and a real model behind the door.
struct Maker {
    core: Core,
    records: mpsc::Receiver<FromHost>,
    /// What the person was told went wrong.
    told: Vec<String>,
    data: Scratch,
    // Last, so the core lets go of the host before the runtime stops.
    _runtime: tokio::runtime::Runtime,
}

impl Maker {
    fn new() -> Maker {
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
        let data = Scratch::new("card-with-ollama");
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .expect("the repository has a real place");
        let ports = Ports {
            store: Box::new(SharedStore::new()),
            clock: Box::new(FixedClock::at_the_first_build()),
            files: Box::new(DiskFiles),
            host: Box::new(host),
            source: Box::new(FolderSource::new(folder.clone())),
            runner: Box::new(FakeRunner::new()),
            forge: Box::new(FakeFolders::new()),
            doers: vec![Box::new(FakeDoers::new(vec![coder()]))],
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
        Maker {
            core,
            records,
            told: Vec::new(),
            data,
            _runtime: runtime,
        }
    }

    /// Says `text` as the person and gives the card once the card maker has
    /// ended its turn, with what it did on the way, printed and as words for
    /// a failure.
    fn card_from(&mut self, text: &str) -> (CardView, String) {
        let began = Instant::now();
        let views = self.core.handle(Event::Intent(Intent::Say {
            card: None,
            text: text.to_owned(),
            request: String::from("k1"),
        }));
        self.hear(views);
        let mut card = self.card();
        while card.draft.as_ref().is_some_and(|draft| draft.thinking) {
            let left = WAIT.saturating_sub(began.elapsed());
            let record = self.records.recv_timeout(left).expect("the card in time");
            let views = self.core.handle(Event::Host(record));
            self.hear(views);
            card = self.card();
        }
        let did = format!(
            "\n\"{text}\" ({}s)\n{}\ntold the person: {:?}\ncard: {:?}\nbrief: {}\nfirst: {:?}\ndraft: {:?}\n",
            began.elapsed().as_secs(),
            self.steps(),
            self.told,
            card.what,
            card.brief,
            card.first,
            card.draft,
        );
        println!("{did}");
        (card, did)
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
        sessions::entries(&DiskFiles, self.data.path(), 0)
            .expect("the session reads")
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

/// Whatever the model does on the way, the person ends with a card that is
/// ready, or with a question to answer, and is told of no failure.
#[rstest]
#[case::a_real_wish(A_REAL_WISH)]
#[case::one_that_needs_a_look("the card maker stops too early, find out why and fix it")]
#[case::a_vague_one("it is too slow")]
#[case::not_about_code("remind me to buy milk on the way home")]
#[ignore = "needs Ollama on this device, with the model pulled"]
fn a_sentence_becomes_a_ready_card_or_a_question(#[case] sentence: &str) {
    let (card, did) = Maker::new().card_from(sentence);

    let draft = card.draft.expect("a draft");
    assert!(draft.ready || draft.asking.is_some(), "neither: {did}");
    assert!(!draft.ready || !card.brief.is_empty(), "no brief: {did}");
    assert!(did.contains("told the person: []"), "a failure: {did}");
}

/// The card maker knows what the design loop is for: work that changes code
/// goes through it, and a chore does not.
#[rstest]
#[case::code(A_REAL_WISH, Some(WEAVE))]
#[case::a_chore("remind me to buy milk on the way home", None)]
#[ignore = "needs Ollama on this device, with the model pulled"]
fn a_card_goes_through_the_design_loop_when_it_changes_code(
    #[case] sentence: &str,
    #[case] weave: Option<&str>,
) {
    let (card, did) = Maker::new().card_from(sentence);

    let first = card.first.map(|first| first.weave);
    assert_eq!(first.as_deref(), weave, "{did}");
}
