// SPDX-License-Identifier: LicenseRef-Proprietary
//! Test support: one desk with a real git repository, the git adapter, and
//! the core over a store on the disk. Only the model, its tools, and the
//! gate's process are fakes.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use thread_flow_domain::entry::{Change, Entry};
use thread_flow_domain::resource::Source;
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::host::{Ending, FromHost, Model, Outcome, Tool};
use thread_flow_ports::{Location, Store as _};
use thread_flow_protocol::{
    Action, ActionKind, CardView, DoerChoice, Intent, Permission, View, ViewRef,
};
use thread_flow_server::folder::GitFolders;
use thread_flow_server::source::FolderSource;
use thread_flow_service::core::{Core, Event, Ports, Settings};
use thread_flow_service::fakes::{
    FakeMail, FakeNotify, FakeProbe, FakeRunner, FixedClock, MemoryFiles, RecordingHost,
};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{Folder, MergePolicy, Registry};
use thread_flow_service::runs;

use crate::common::{Scratch, git, put, repo_with};

/// The setting the outside ledger is kept under.
const LEDGER: &str = "outside-events";

/// A folder named `id` at `location`, whose default branch is `main` and
/// whose gate always passes.
pub fn folder(id: &str, location: PathBuf, place_root: Option<PathBuf>) -> Folder {
    Folder {
        id: id.to_owned(),
        name: id.to_owned(),
        location: Location::local(location),
        remote: None,
        branch: String::from("main"),
        gate: vec![String::from("true")],
        place_root: place_root.map(Location::local),
        merge: MergePolicy::Person,
        scripts: Vec::new(),
        patience: Duration::from_secs(86_400),
        source: Source::User,
    }
}

/// The desk, with the person's folder `repo` on it.
pub struct Desk {
    pub scratch: Scratch,
    /// The person's own checkout, on `main`.
    pub root: PathBuf,
    pub core: Core,
    pub runner: FakeRunner,
}

impl Desk {
    /// A desk whose folder holds one commit.
    pub fn new(test: &str) -> Desk {
        Desk::with(test, None, None)
    }

    /// A desk whose store already keeps `ledger`, and whose folder has the
    /// remote named `remote`.
    pub fn with(test: &str, ledger: Option<&str>, remote: Option<&str>) -> Desk {
        let (scratch, root) = repo_with(test, &[("notes.txt", "before\n")]);
        let mut body = folder("repo", root.clone(), Some(scratch.join("places")));
        body.remote = remote.map(str::to_owned);
        let mut store = SqliteStore::open(&scratch.join("store.db")).expect("the store");
        let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("a registry");
        registry
            .add_folder(&mut store, body.clone(), SystemTime::UNIX_EPOCH)
            .expect("the folder registers");
        if let Some(ledger) = ledger {
            store
                .keep_setting(LEDGER, ledger.as_bytes())
                .expect("the ledger is kept");
        }
        let registry = Arc::new(Mutex::new(registry));
        // The adapter knows the folder on its own, not by following the
        // registry: the folder registry leaves the app, and a place is
        // answered from the run's own record (ADR 0034, `FOLD-calls`).
        let mut folders = GitFolders::new(scratch.join("fallback"));
        folders
            .register(&body)
            .expect("the adapter knows the folder");
        let settings = Settings {
            dealer_speaks: false,
            character: String::from("coder"),
            model: Some(Model {
                provider: String::from("test"),
                model: String::from("model"),
            }),
            tools: vec![Tool::Read, Tool::Edit, Tool::Write, Tool::Run],
            scripts: true,
            folder: root.clone(),
            data: scratch.join("data"),
            permissions: Permissions::none()
                .with(ActionKind::ChangeFile, Permission::Alone)
                .with(ActionKind::Publish, Permission::Propose),
            registry,
            version: String::from("test"),
        };
        let runner = FakeRunner::new();
        let ports = Ports {
            source: Box::new(FolderSource::new(root.clone())),
            forge: Box::new(folders),
            store: Box::new(store),
            clock: Box::new(FixedClock::at_the_first_build()),
            files: Box::new(MemoryFiles::new()),
            host: Box::new(RecordingHost::new()),
            runner: Box::new(runner.clone()),
            doers: Vec::new(),
            probe: Box::new(FakeProbe::new()),
            mail: Box::new(FakeMail::new()),
            notify: Box::new(FakeNotify::new()),
        };
        let mut core = Core::new(ports, settings);
        core.handle(Event::Host(FromHost::Ready {
            versions: String::from("test"),
        }));
        Desk {
            scratch,
            root,
            core,
            runner,
        }
    }

    /// A new card for a character, whose run starts in a place of its own.
    pub fn card(&mut self) -> u64 {
        let views = self.core.handle(Event::Intent(Intent::NewCard {
            what: String::from("make the change"),
            doer: DoerChoice::Character,
            waits_on: Vec::new(),
            request: String::from("the-card"),
        }));
        views
            .iter()
            .find_map(|view| match view {
                View::Go {
                    view: ViewRef::Card { number },
                } => Some(*number),
                _ => None,
            })
            .expect("a new card")
    }

    /// The character changes a file and its run ends, which commits the work
    /// and pushes the card's branch. Answers the sha of that commit.
    pub fn work(&mut self, card: u64) -> String {
        put(
            &self.scratch.join(&format!("places/{card}/notes.txt")),
            "after\n",
        );
        self.settle(card);
        git(
            &self.scratch.join(&format!("places/{card}")),
            &["rev-parse", "HEAD"],
        )
    }

    /// The card's run ends.
    pub fn settle(&mut self, card: u64) {
        self.core.handle(Event::Host(FromHost::Settled {
            run: runs::run_id(card),
            ending: Ending::Done {
                text: String::from("done"),
            },
            spent_ms: 0,
        }));
    }

    /// The card's gate passes.
    pub fn pass(&mut self, card: u64) {
        self.core.handle(Event::Ran {
            card,
            id: runs::gate_question(card),
            outcome: Outcome::Ran {
                code: Some(0),
                output: String::from("the gate passed"),
            },
        });
    }

    /// The person accepts the card.
    pub fn accept(&mut self, card: u64) {
        let views = self.core.handle(Event::Intent(Intent::Move {
            card,
            action: Action::Accept,
        }));
        assert!(
            !views.iter().any(|view| matches!(view, View::Failed(_))),
            "{views:?}"
        );
    }

    /// The person commits on the branch their checkout is on. Answers its
    /// sha.
    pub fn commit(&self, file: &str) -> String {
        put(&self.root.join(file), "the person's\n");
        git(&self.root, &["add", "--all"]);
        git(&self.root, &["commit", "--quiet", "-m", "the person's"]);
        git(&self.root, &["rev-parse", "HEAD"])
    }

    /// The server's poller looks at the folder once.
    pub fn poll(&mut self) {
        self.core.handle(Event::Poll);
    }

    pub fn view(&mut self, card: u64) -> CardView {
        let mut views = self.core.handle(Event::Intent(Intent::Show {
            view: ViewRef::Card { number: card },
        }));
        let View::Card(view) = views.swap_remove(0) else {
            panic!("a card");
        };
        *view
    }

    /// Every merge the store keeps, as its card, the branch it landed on,
    /// and the sha that landed.
    pub fn merges(&self) -> Vec<(u64, String, String)> {
        self.entries()
            .into_iter()
            .filter_map(|entry| match entry.change {
                Change::Merge {
                    card, branch, sha, ..
                } => Some((card.number(), branch, sha)),
                _ => None,
            })
            .collect()
    }

    /// Every entry the store keeps.
    pub fn entries(&self) -> Vec<Entry> {
        self.store().entries().expect("the entries")
    }

    /// The outside ledger as the store keeps it.
    pub fn ledger(&self) -> Option<Vec<u8>> {
        self.store().setting(LEDGER).expect("the setting")
    }

    fn store(&self) -> SqliteStore {
        SqliteStore::open(&self.scratch.join("store.db")).expect("the store")
    }
}
