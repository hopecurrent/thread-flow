// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the tests that put the card maker on a real model share: the model
//! Ollama serves on this device, the core, the model host and its loop, the
//! model door, and this repository as the working folder. There is no app, no
//! port, no stol, no key and no cost.
#![allow(
    dead_code,
    reason = "each test file uses its own part of these helpers"
)]

use crate::common::{self, SharedStore};
use crate::device::Scratch;
use crate::replay;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use thread_flow_inference::{Adapters, profiles};
use thread_flow_ports::host::{FromHost, Model};
use thread_flow_ports::{DoerId, DoerInfo, DoerSource};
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
use thread_flow_testkit::place::real_place;
use thread_flow_testkit::weave::FakeWeave;

/// The model asked when the environment names none.
pub const MODEL: &str = "gpt-oss:20b";

/// The longest one turn may take on this device.
pub const WAIT: Duration = Duration::from_secs(600);

/// The weave the person's folder is known to have, which is the one the card
/// maker may offer.
pub const WEAVE: &str = "design-loop";

/// The draft the card maker is shown as sound: it offers the design loop,
/// which is the one weave the person's folder is known to have.
pub const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "why": "Turns a request to change code in a folder into a checked issue that says what to change and how to know it is done.",
  "start": "asked",
  "state": {
    "asked": { "move": [{ "completed": "written" }] },
    "written": { "why": "The issue is written.", "rests": "finished" }
  }
}"#;

/// The model this run asks, as Ollama serves it to the app: its context is
/// the one the server was started with, since the app cannot set it through
/// Ollama's OpenAI-compatible API either. Ollama is asked that it holds the
/// model, so a test that cannot reach it fails and says so.
async fn model() -> Model {
    let name = std::env::var("THREAD_FLOW_OLLAMA_MODEL").unwrap_or_else(|_| MODEL.to_owned());
    let shown = reqwest::Client::new()
        .post("http://127.0.0.1:11434/api/show")
        .body(json!({ "model": name }).to_string())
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

/// The core, its host, and a real model behind the door, with `doers` at
/// work on the person's card.
pub struct Bench {
    /// The core the test drives.
    pub core: Core,
    /// What the host said, oldest first.
    pub records: mpsc::Receiver<FromHost>,
    /// What the person was told went wrong.
    pub told: Vec<String>,
    /// The scratch folder the core keeps the sessions in.
    pub data: Scratch,
    // Last, so the core lets go of the host before the runtime stops.
    _runtime: tokio::runtime::Runtime,
}

impl Bench {
    /// A bench with the fakes behind it, the person's data in a scratch
    /// folder named for `test`, and `doers` at work on the card.
    pub fn open(test: &str, doers: Vec<DoerInfo>) -> Bench {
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
        let data = Scratch::new(test);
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
            doers: doers
                .into_iter()
                .map(|doer| -> Box<dyn DoerSource + Send> { Box::new(FakeDoers::new(vec![doer])) })
                .collect(),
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
        Bench {
            core,
            records,
            told: Vec::new(),
            data,
            _runtime: runtime,
        }
    }

    /// Keeps what the person was told went wrong in `views`.
    pub fn hear(&mut self, views: Vec<View>) {
        let failed = views.into_iter().filter_map(|view| match view {
            View::Failed(failed) => Some(format!("{failed:?}")),
            _ => None,
        });
        self.told.extend(failed);
    }

    /// The card the person's folder holds.
    pub fn card(&mut self) -> CardView {
        let views = self.core.handle(Event::Intent(Intent::Show {
            view: ViewRef::Card { number: 0 },
        }));
        match views.into_iter().next() {
            Some(View::Card(card)) => *card,
            other => panic!("a card, not {other:?}"),
        }
    }

    /// The card's session, oldest entry first.
    pub fn entries(&self) -> Vec<Value> {
        sessions::entries(&DiskFiles, self.data.path(), 0).expect("the session reads")
    }

    /// Each thing the model said or called, a line each.
    pub fn steps(&self) -> String {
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

/// One part of a message, cut to a line.
fn step(part: &Value) -> String {
    let words = match part["type"].as_str() {
        Some("toolCall") => format!("  call {} {}", part["name"], part["arguments"]),
        _ => format!("    {}", part["text"]),
    };
    words.chars().take(240).collect()
}

/// The character who writes code.
pub fn coder() -> DoerInfo {
    character("Coder", "write code")
}

/// The character who writes prose.
pub fn writer() -> DoerInfo {
    character("Writer", "write prose")
}

/// A character by `name` whose one capability is `capability`.
fn character(name: &str, capability: &str) -> DoerInfo {
    DoerInfo {
        who: DoerId::Character {
            name: name.to_owned(),
            model: String::from("model"),
        },
        capabilities: vec![capability.to_owned()],
        meets_every_need: false,
        free_now: true,
        cost: 1.0,
    }
}
