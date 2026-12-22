// SPDX-License-Identifier: LicenseRef-Proprietary
//! Test data builders shared by the test files: a core over the fakes with a
//! handle to each fake, a store that can be told to fail, a device that can
//! refuse one kind of step, entries for a store, records a host would send,
//! and session entries in pi's format.
#![allow(
    dead_code,
    reason = "each test file uses its own part of the shared builders"
)]

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fmt::Debug;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use thread_flow_domain::commitment::{Move, Party, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::resource::{Kind, Resource};
use thread_flow_domain::task::{Doer, DoneWhen};
use thread_flow_persistence::{MemoryStore, Request};
use thread_flow_ports::Store;
use thread_flow_ports::host::{Ending, FromHost, Model, Outcome, Question, ToHost, Tool};
use thread_flow_ports::{Clock, Files, Source};
use thread_flow_protocol::{
    CardView, Decision, DoerChoice, Failed, Fault, Intent, ListView, Part, View, ViewRef,
};
use thread_flow_service::core::{Core, Event, Ports, Settings};
use thread_flow_service::fakes::{FakeMail, FakeProbe};
use thread_flow_service::fakes::{
    FakeNotify, FakeRunner, FixedClock, InPlace, MemoryFiles, RecordingHost,
};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{ProviderProfile, Registry};
use thread_flow_service::runs::run_id;
use thread_flow_service::tape::{TapeDeck, TapedWeave, Turn};
use thread_flow_testkit::folder::FakeFolders;
use thread_flow_testkit::weave::FakeWeave;

/// The working folder of every test.
pub const FOLDER: &str = "/work";
/// The data folder of every test.
pub const DATA: &str = "/data";
/// The name of the person's character.
pub const CHARACTER: &str = "helper";
/// The audit file of every test.
pub const AUDIT_FILE: &str = "/data/audit.jsonl";

/// The time every built entry carries: 2026-11-21T12:00:00Z.
pub fn at() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_262_400)
}

/// A folder of a test's own, removed when the value is dropped.
pub struct Scratch(PathBuf);

/// The number of the next scratch folder, so two tests never share one.
static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

impl Scratch {
    /// A new, empty folder whose name holds `test`.
    pub fn new(test: &str) -> Scratch {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.subsec_nanos());
        let seq = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "thread-flow-service-{test}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("the scratch folder");
        Scratch(root)
    }

    /// A path inside the folder.
    pub fn join(&self, rest: &str) -> PathBuf {
        self.0.join(rest)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

/// A clock a test keeps a handle to after the core takes it.
pub struct SharedClock(pub Arc<FixedClock>);

impl Clock for SharedClock {
    fn now(&self) -> SystemTime {
        self.0.now()
    }

    fn offset(&self, at: SystemTime) -> i32 {
        self.0.offset(at)
    }
}

/// The fake store behind a handle, which can be told to fail its reads, or
/// its appends after some more succeed.
#[derive(Clone, Default)]
pub struct SharedStore {
    inner: Arc<Mutex<MemoryStore>>,
    reads_fail: Arc<Mutex<bool>>,
    appends_left: Arc<Mutex<Option<usize>>>,
    settings_fail: Arc<Mutex<bool>>,
}

impl SharedStore {
    /// A store with no entry.
    pub fn new() -> SharedStore {
        SharedStore::default()
    }

    /// A store that already holds `entries`.
    pub fn holding(entries: &[Entry]) -> SharedStore {
        let store = SharedStore::new();
        entries.iter().for_each(|entry| {
            store
                .inner
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .append(entry)
                .expect("the fake store never fails");
        });
        store
    }

    /// Makes every read fail, or succeed again.
    pub fn fail_reads(&self, fail: bool) {
        *self
            .reads_fail
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = fail;
    }

    /// Makes the store refuse every setting, or keep them again.
    pub fn fail_settings(&self, fail: bool) {
        *self
            .settings_fail
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = fail;
    }

    /// What the store holds under `name` now.
    pub fn held_setting(&self, name: &str) -> Option<Vec<u8>> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .setting(name)
            .expect("the fake store never fails")
    }

    /// Lets `more` appends succeed, and makes every later one fail.
    pub fn fail_appends_after(&self, more: usize) {
        *self
            .appends_left
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(more);
    }

    /// Every request the fake store got.
    pub fn requests(&self) -> Vec<Request> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .requests()
    }

    /// How many times the store was read.
    pub fn reads(&self) -> usize {
        self.requests()
            .iter()
            .filter(|r| matches!(r, Request::Entries))
            .count()
    }

    /// Every entry appended, in order.
    pub fn appended(&self) -> Vec<Entry> {
        self.requests()
            .into_iter()
            .filter_map(|r| match r {
                Request::Append(entry) => Some(entry),
                _ => None,
            })
            .collect()
    }

    /// Every change appended, in order.
    pub fn changes(&self) -> Vec<Change> {
        self.appended().into_iter().map(|e| e.change).collect()
    }

    /// Every setting the store was told to keep, in order.
    pub fn kept_settings(&self) -> Vec<(String, Vec<u8>)> {
        self.requests()
            .into_iter()
            .filter_map(|r| match r {
                Request::KeepSetting(name, body) => Some((name, body)),
                _ => None,
            })
            .collect()
    }
}

impl Store for SharedStore {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        let left = *self
            .appends_left
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match left {
            Some(0) => return Err(io::Error::other("the store cannot append")),
            Some(left) => {
                *self
                    .appends_left
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(left - 1);
            }
            None => {}
        }
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .append(entry)
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        if *self
            .reads_fail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        {
            return Err(io::Error::other("the store cannot be read"));
        }
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries()
    }

    fn keep_setting(&mut self, name: &str, setting: &[u8]) -> io::Result<()> {
        if *self
            .settings_fail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        {
            return Err(io::Error::other("the store keeps no setting"));
        }
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keep_setting(name, setting)
    }

    fn setting(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .setting(name)
    }

    fn keep_resource(&mut self, resource: &Resource) -> io::Result<()> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keep_resource(resource)
    }

    fn resource(&self, kind: Kind, id: &str) -> io::Result<Option<Resource>> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .resource(kind, id)
    }

    fn resources(&self, kind: Kind) -> io::Result<Vec<Resource>> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .resources(kind)
    }

    fn remove_resource(&mut self, kind: Kind, id: &str) -> io::Result<()> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove_resource(kind, id)
    }
}

/// A store that fails every read.
pub struct UnreadableStore;

impl Store for UnreadableStore {
    fn append(&mut self, _entry: &Entry) -> io::Result<()> {
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        Err(io::Error::other("the store cannot be read"))
    }
}

/// A store that reads as empty and fails every append.
pub struct FullStore;

impl Store for FullStore {
    fn append(&mut self, _entry: &Entry) -> io::Result<()> {
        Err(io::Error::other("the store is full"))
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        Ok(Vec::new())
    }
}

/// One kind of step on the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// `Files::resolve`.
    Resolve,
    /// `Files::read`.
    Read,
    /// `Files::size`.
    Size,
    /// `Files::write`.
    Write,
    /// `Files::append`.
    Append,
}

/// The fake device, which can also refuse every step of one kind.
#[derive(Clone, Default)]
pub struct PickyFiles {
    inner: MemoryFiles,
    refused: Arc<Mutex<Vec<Op>>>,
}

impl PickyFiles {
    /// A device over `inner` that refuses nothing more than `inner` does.
    pub fn over(inner: MemoryFiles) -> PickyFiles {
        PickyFiles {
            inner,
            refused: Arc::default(),
        }
    }

    /// Makes the device refuse every step of this kind from now on.
    pub fn refuse_every(&self, op: Op) {
        self.refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(op);
    }

    fn check(&self, op: Op) -> io::Result<()> {
        if self
            .refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&op)
        {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the device refused this kind of step",
            ))
        } else {
            Ok(())
        }
    }
}

impl Files for PickyFiles {
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        self.check(Op::Resolve)?;
        self.inner.resolve(path)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.check(Op::Read)?;
        self.inner.read(path)
    }

    fn size(&self, path: &Path) -> io::Result<u64> {
        self.check(Op::Size)?;
        self.inner.size(path)
    }

    fn write(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.check(Op::Write)?;
        self.inner.write(path, bytes)
    }

    fn append(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.check(Op::Append)?;
        self.inner.append(path, bytes)
    }
}

/// A provider's model, for the settings a core test gives.
pub fn a_model() -> Model {
    Model {
        provider: String::from("test"),
        model: String::from("model"),
    }
}

/// Settings with a model, every tool, and a new character's permissions.
pub fn settings() -> Settings {
    Settings {
        dealer_speaks: false,
        character: String::from(CHARACTER),
        model: Some(a_model()),
        tools: vec![Tool::Read, Tool::Edit, Tool::Write],
        scripts: true,
        folder: PathBuf::from(FOLDER),
        data: PathBuf::from(DATA),
        permissions: Permissions::for_a_new_character(),
        registry: std::sync::Arc::new(std::sync::Mutex::new(Registry::default())),
        version: String::from("0.1.0-test"),
    }
}

/// The same settings with no model set.
pub fn settings_with_no_model() -> Settings {
    Settings {
        model: None,
        ..settings()
    }
}

/// The same settings with other permissions.
pub fn settings_with(permissions: Permissions) -> Settings {
    Settings {
        permissions,
        ..settings()
    }
}

/// A core over the fakes, with a handle to each fake.
pub struct Kit {
    /// The core.
    pub core: Core,
    /// The store.
    pub store: SharedStore,
    /// The clock.
    pub clock: Arc<FixedClock>,
    /// What the device holds.
    pub files: MemoryFiles,
    /// The device, to make it refuse a kind of step.
    pub device: PickyFiles,
    /// The model host.
    pub host: RecordingHost,
    /// The runner of scripts.
    pub runner: FakeRunner,
    /// The mailboxes.
    pub mail: FakeMail,
    /// The folders' places.
    pub folders: FakeFolders,
    /// What the wrapper was told.
    pub notify: FakeNotify,
    /// The tape the core's ports are taped on, when the kit was started with
    /// one; none for a kit over the bare fakes.
    deck: Option<TapeDeck>,
    /// The turns the deck has made, one for each event the kit handed the
    /// core, when the kit was started with a tape.
    turns: Vec<Turn>,
    next: u64,
}

/// The provider the settings tests use: a local host with nothing else set.
#[must_use]
pub fn local_provider() -> ProviderProfile {
    ProviderProfile {
        id: String::from("local"),
        label: String::from("Local"),
        base_url: String::from("http://127.0.0.1:11434/v1"),
        key_env: Vec::new(),
        base_env: Vec::new(),
        models: Vec::new(),
        hosted: false,
        enabled: true,
        preferences: Default::default(),
        quirks: Default::default(),
        keep_alive: None,
        context_from: None,
        last_test: None,
    }
}

/// `settings` with the model on [`local_provider`], which the registry holds.
#[must_use]
pub fn on_a_local_provider(settings: Settings) -> Settings {
    let registry = Registry::load(&MemoryStore::new(), vec![local_provider()], Vec::new())
        .expect("a registry");
    Settings {
        model: Some(Model {
            provider: String::from("local"),
            model: String::from("model"),
        }),
        registry: Arc::new(Mutex::new(registry)),
        ..settings
    }
}

/// The settings intent that adds a weave answering at `address`, under `id`,
/// with its token in `token_env` when it asks one.
pub fn add_weave(id: &str, address: &str, token_env: Option<&str>) -> Intent {
    Intent::Settings {
        op: thread_flow_protocol::SettingsOp::AddWeave {
            weave: thread_flow_protocol::WeaveInput {
                id: id.to_owned(),
                name: id.to_uppercase(),
                address: address.to_owned(),
                token_env: token_env.map(str::to_owned),
                runs: None,
                settings: Vec::new(),
            },
        },
    }
}

/// A core with the usual settings, an empty store, and the host down.
pub fn kit() -> Kit {
    kit_over(settings(), &[])
}

/// A core with these settings and an empty store.
pub fn kit_with(settings: Settings) -> Kit {
    kit_over(settings, &[])
}

/// A core with these settings over a store that already keeps these
/// settings, so a core's start reads what another left there.
pub fn kit_keeping(settings: Settings, kept: &[(String, Vec<u8>)]) -> Kit {
    let source = InPlace::new(settings.folder.clone());
    kit_from_doers_with(settings, &[], Box::new(source), Vec::new(), kept)
}

/// A core with the usual settings, with the registry it shares with the
/// test.
pub fn kit_sharing() -> (Kit, Arc<Mutex<thread_flow_service::resources::Registry>>) {
    let registry = Arc::new(Mutex::new(
        thread_flow_service::resources::Registry::default(),
    ));
    let kit = kit_with(Settings {
        registry: Arc::clone(&registry),
        ..settings()
    });
    (kit, registry)
}

/// A core with the usual settings whose host has said it is ready.
pub fn kit_up() -> Kit {
    let mut kit = kit();
    kit.ready();
    kit
}

/// A core with these settings over a store that already holds `entries`,
/// whose cards work in the working folder itself.
pub fn kit_over(settings: Settings, entries: &[Entry]) -> Kit {
    let source = InPlace::new(settings.folder.clone());
    kit_from(settings, entries, Box::new(source))
}

/// A core reopened over what another left behind: the same store, and the
/// same sessions, which is what a restart is. A card's account, a question and
/// an answer outlive it; what the core held only in memory does not.
pub fn reopened(settings: Settings, kit: &Kit) -> Kit {
    let source = InPlace::new(settings.folder.clone());
    let again = kit_from_doers_with(
        settings,
        &kit.store.appended(),
        Box::new(source),
        Vec::new(),
        &kit.store.kept_settings(),
    );
    for (path, bytes) in kit.files.all() {
        again.files.put(&path.display().to_string(), &bytes);
    }
    again
}

/// A core with these settings and an empty store, whose cards work in
/// `source`'s scratch areas.
/// A core over a folder resource in a scratch repository, with the fake
/// folder registered and the host up.
pub fn folder_kit(test: &str, gate: &[&str]) -> (Scratch, Kit) {
    use thread_flow_service::resources::{Folder, MergePolicy, Registry};
    let scratch = Scratch::new(test);
    let repo = scratch.join("repo");
    fs::create_dir_all(&repo).expect("the folder");
    let places = scratch.join("places");
    fs::create_dir_all(&places).expect("the place root");
    let folder = Folder::new(
        "repo",
        "Repo",
        thread_flow_ports::Location::local(&repo),
        None,
        "main",
        gate.iter().map(|word| (*word).to_owned()).collect(),
        Some(thread_flow_ports::Location::local(&places)),
        MergePolicy::Person,
        thread_flow_domain::resource::Source::User,
    )
    .expect("a folder");
    let mut store = MemoryStore::new();
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("a registry");
    registry
        .add_folder(&mut store, folder.clone(), at())
        .expect("the folder registers");
    let permissions = Permissions::none()
        .with(
            thread_flow_protocol::ActionKind::ChangeFile,
            thread_flow_protocol::Permission::Alone,
        )
        .with(
            thread_flow_protocol::ActionKind::Publish,
            thread_flow_protocol::Permission::Propose,
        );
    let mut settings = settings_with(permissions);
    settings.registry = Arc::new(Mutex::new(registry));
    let mut kit = kit_with(settings);
    kit.folders.register(&folder).expect("the fake folder");
    kit.ready();
    (scratch, kit)
}

/// A code card whose run changed and pushed its place, with the head sha.
pub fn code_card(kit: &mut Kit) -> (u64, String) {
    use thread_flow_ports::Folder as _;
    let card = kit.new_card(
        "make the change",
        thread_flow_protocol::DoerChoice::Character,
        &[],
    );
    kit.folders.change("repo", card);
    kit.settle_done(card, "I changed it");
    let head = kit.folders.head("repo", card).expect("the place head").sha;
    (card, head)
}

pub fn kit_with_source(settings: Settings, source: Box<dyn Source + Send>) -> Kit {
    kit_from(settings, &[], source)
}

/// A core with these settings and these doer sources, over an empty store.
pub fn kit_with_doers(
    settings: Settings,
    doers: Vec<Box<dyn thread_flow_ports::DoerSource + Send>>,
) -> Kit {
    let folder = settings.folder.clone();
    kit_from_doers(settings, &[], Box::new(InPlace::new(folder)), doers)
}

fn kit_from(settings: Settings, entries: &[Entry], source: Box<dyn Source + Send>) -> Kit {
    kit_from_doers(settings, entries, source, Vec::new())
}

fn kit_from_doers(
    settings: Settings,
    entries: &[Entry],
    source: Box<dyn Source + Send>,
    doers: Vec<Box<dyn thread_flow_ports::DoerSource + Send>>,
) -> Kit {
    kit_from_doers_with(settings, entries, source, doers, &[])
}

fn kit_from_doers_with(
    settings: Settings,
    entries: &[Entry],
    source: Box<dyn Source + Send>,
    doers: Vec<Box<dyn thread_flow_ports::DoerSource + Send>>,
    kept: &[(String, Vec<u8>)],
) -> Kit {
    let fakes = Fakes::new(entries, kept);
    let core = Core::new(fakes.ports(source, doers), settings);
    fakes.kit(core, None, Vec::new())
}

/// Every fake a kit is built over, so a kit over the bare fakes and a kit
/// over a tape share one setup.
struct Fakes {
    store: SharedStore,
    clock: Arc<FixedClock>,
    files: MemoryFiles,
    device: PickyFiles,
    host: RecordingHost,
    runner: FakeRunner,
    mail: FakeMail,
    folders: FakeFolders,
    notify: FakeNotify,
}

impl Fakes {
    /// The fakes, the store holding `entries` and `kept`.
    fn new(entries: &[Entry], kept: &[(String, Vec<u8>)]) -> Fakes {
        let mut store = SharedStore::holding(entries);
        for (name, body) in kept {
            Store::keep_setting(&mut store, name, body).expect("the fake store keeps a setting");
        }
        let files = MemoryFiles::new();
        Fakes {
            store,
            clock: Arc::new(FixedClock::at_the_first_build()),
            device: PickyFiles::over(files.clone()),
            files,
            host: RecordingHost::new(),
            runner: FakeRunner::new(),
            mail: FakeMail::new(),
            folders: FakeFolders::new(),
            notify: FakeNotify::new(),
        }
    }

    /// Every port over these fakes.
    fn ports(
        &self,
        source: Box<dyn Source + Send>,
        doers: Vec<Box<dyn thread_flow_ports::DoerSource + Send>>,
    ) -> Ports {
        Ports {
            store: Box::new(self.store.clone()),
            clock: Box::new(SharedClock(Arc::clone(&self.clock))),
            files: Box::new(self.device.clone()),
            host: Box::new(self.host.clone()),
            source,
            runner: Box::new(self.runner.clone()),
            forge: Box::new(self.folders.clone()),
            doers,
            probe: Box::new(FakeProbe::new()),
            mail: Box::new(self.mail.clone()),
            notify: Box::new(self.notify.clone()),
        }
    }

    /// The kit over `core`, with the deck and turns a taped kit keeps.
    fn kit(self, core: Core, deck: Option<TapeDeck>, turns: Vec<Turn>) -> Kit {
        Kit {
            core,
            store: self.store,
            clock: self.clock,
            files: self.files,
            device: self.device,
            host: self.host,
            runner: self.runner,
            mail: self.mail,
            folders: self.folders,
            notify: self.notify,
            deck,
            turns,
            next: 100,
        }
    }
}

/// A core over the fakes with every port taped and the weave port the fake
/// `weave`, so the whole session is a tape (`WEAVE-port`, `WEAVE-calls`).
/// Answers the kit, whose turns are the tape's, and the deck they are kept
/// on.
pub fn kit_taped(
    settings: Settings,
    doers: Vec<Box<dyn thread_flow_ports::DoerSource + Send>>,
    weave: FakeWeave,
) -> Kit {
    let folder = settings.folder.clone();
    let source: Box<dyn Source + Send> = Box::new(InPlace::new(folder));
    let fakes = Fakes::new(&[], &[]);
    let deck = TapeDeck::recording();
    let mut core = Core::new(deck.recording_ports(fakes.ports(source, doers)), settings);
    core.set_weave(Box::new(TapedWeave::new(
        deck.clone(),
        Some(Box::new(weave)),
    )));
    fakes.kit(core, Some(deck), Vec::new())
}

impl Kit {
    fn fresh(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Hands the core one intent.
    pub fn intent(&mut self, intent: Intent) -> Vec<View> {
        self.handle(Event::Intent(intent))
    }

    /// Hands the core one record from the host.
    pub fn host_says(&mut self, record: FromHost) -> Vec<View> {
        self.handle(Event::Host(record))
    }

    /// Hands the core one event, keeping the turn on the tape when the kit
    /// was started with one, and answers the views.
    pub fn handle(&mut self, event: Event) -> Vec<View> {
        match self.deck.clone() {
            Some(deck) => {
                let turn = deck.handle(&mut self.core, event);
                let views = turn.views.clone();
                self.turns.push(turn);
                views
            }
            None => self.core.handle(event),
        }
    }

    /// The turns the deck has made, one for each event the kit handed the
    /// core, when the kit was started with a tape.
    #[must_use]
    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    /// The host says it is ready, in the core's protocol.
    pub fn ready(&mut self) -> Vec<View> {
        self.host_says(ready())
    }

    /// Shows one screen.
    pub fn show(&mut self, view: ViewRef) -> Vec<View> {
        self.intent(Intent::Show { view })
    }

    /// Starts a new card with a fresh key, and gives its number.
    pub fn new_card(&mut self, what: &str, doer: DoerChoice, waits_on: &[u64]) -> u64 {
        let request = format!("key-{}", self.fresh());
        let views = self.intent(Intent::NewCard {
            what: what.to_owned(),
            doer,
            waits_on: waits_on.to_vec(),
            request,
        });
        match views.first() {
            Some(View::Go {
                view: ViewRef::Card { number },
            }) => *number,
            other => panic!("a new card answers with its number, not {other:?}"),
        }
    }

    /// One card's view.
    pub fn card(&mut self, number: u64) -> CardView {
        match self.show(ViewRef::Card { number }).into_iter().next() {
            Some(View::Card(card)) => *card,
            other => panic!("card {number} shows as a card, not {other:?}"),
        }
    }

    /// The list.
    /// The faults the status screen shows, newest first, each as its part,
    /// its card and its words.
    pub fn faults(&mut self) -> Vec<(Part, Option<u64>, String)> {
        match self.show(ViewRef::Status).into_iter().next() {
            Some(View::Status(view)) => view
                .faults
                .into_iter()
                .map(|fault: Fault| (fault.part, fault.card, fault.text))
                .collect(),
            other => panic!("the status did not show: {other:?}"),
        }
    }

    pub fn list(&mut self) -> ListView {
        match self.show(ViewRef::List).into_iter().next() {
            Some(View::List(list)) => list,
            other => panic!("the list shows as a list, not {other:?}"),
        }
    }

    /// Asks one question for the run on `card` and gives the core's reply.
    pub fn ask(&mut self, card: u64, question: Question) -> Outcome {
        self.ask_as(&run_id(card), question)
    }

    /// Asks one question under any run id and gives the core's reply.
    pub fn ask_as(&mut self, run: &str, question: Question) -> Outcome {
        let id = self.fresh();
        let before = self.host.records().len();
        self.host_says(FromHost::Ask {
            id,
            run: run.to_owned(),
            question,
        });
        let after = self.host.records();
        after
            .get(before..)
            .unwrap_or_default()
            .iter()
            .find_map(|record| match record {
                ToHost::Reply { id: to, outcome } if *to == id => Some(outcome.clone()),
                _ => None,
            })
            .expect("the core replied to the question at once")
    }

    /// Asks a question whose answer waits for the person: gives the
    /// question's id and the views, and checks no reply was sent.
    pub fn ask_and_wait(&mut self, card: u64, question: Question) -> (u64, Vec<View>) {
        let id = self.fresh();
        let before = self.replies().len();
        let views = self.host_says(FromHost::Ask {
            id,
            run: run_id(card),
            question,
        });
        assert_eq!(self.replies().len(), before, "no reply before the person");
        (id, views)
    }

    /// Asks whether a tool call may happen.
    pub fn permit(&mut self, card: u64, tool: &str, args: Value) -> Outcome {
        self.ask(
            card,
            Question::Permit {
                tool: tool.to_owned(),
                args,
            },
        )
    }

    /// Asks whether a tool call may happen, where the answer waits for the
    /// person: gives the question's id and the views.
    pub fn propose(&mut self, card: u64, tool: &str, args: Value) -> (u64, Vec<View>) {
        self.ask_and_wait(
            card,
            Question::Permit {
                tool: tool.to_owned(),
                args,
            },
        )
    }

    /// The person answers a waiting question.
    pub fn decide(&mut self, card: u64, ask: u64, decision: Decision) -> Vec<View> {
        self.intent(Intent::Decide {
            card,
            ask: ask.to_string(),
            decision,
        })
    }

    /// The host says the run on `card` ended.
    pub fn settle(&mut self, card: u64, ending: Ending, spent_ms: u64) -> Vec<View> {
        self.host_says(FromHost::Settled {
            run: run_id(card),
            ending,
            spent_ms,
        })
    }

    /// A runner question for `card` ended.
    pub fn ran(&mut self, card: u64, id: u64, outcome: Outcome) -> Vec<View> {
        self.core.handle(Event::Ran { card, id, outcome })
    }

    /// The host says the run on `card` ended with this answer, at no cost.
    pub fn settle_done(&mut self, card: u64, text: &str) -> Vec<View> {
        self.settle(
            card,
            Ending::Done {
                text: text.to_owned(),
            },
            0,
        )
    }

    /// The host says the run on `card` failed with this reason, at no cost.
    pub fn settle_failed(&mut self, card: u64, text: &str) -> Vec<View> {
        self.settle(
            card,
            Ending::Failed {
                text: text.to_owned(),
            },
            0,
        )
    }

    /// The run ids of every run the host was told to start, in order.
    pub fn started(&self) -> Vec<String> {
        self.host
            .records()
            .into_iter()
            .filter_map(|record| match record {
                ToHost::Run { run, .. } => Some(run),
                _ => None,
            })
            .collect()
    }

    /// Every reply the host was sent, in order.
    pub fn replies(&self) -> Vec<(u64, Outcome)> {
        self.host
            .records()
            .into_iter()
            .filter_map(|record| match record {
                ToHost::Reply { id, outcome } => Some((id, outcome)),
                _ => None,
            })
            .collect()
    }

    /// The last record that started a run on `card`.
    pub fn run_record(&self, card: u64) -> ToHost {
        self.host
            .records()
            .into_iter()
            .rev()
            .find(|record| matches!(record, ToHost::Run { run, .. } if *run == run_id(card)))
            .expect("the host was told to start a run on the card")
    }

    /// The instructions of the first run the host was told to start under
    /// the id `run`.
    pub fn system_of(&self, run: &str) -> String {
        self.host
            .records()
            .into_iter()
            .find_map(|record| match record {
                ToHost::Run {
                    run: id, system, ..
                } if id == run => Some(system),
                _ => None,
            })
            .expect("the host was told to start the run")
    }

    /// The prompt of the last run started on `card`.
    pub fn prompt(&self, card: u64) -> String {
        match self.run_record(card) {
            ToHost::Run { prompt, .. } => prompt,
            _ => String::new(),
        }
    }

    /// Every line of the audit file, parsed.
    pub fn audit(&self) -> Vec<Value> {
        self.files
            .text(AUDIT_FILE)
            .lines()
            .map(|line| serde_json::from_str(line).expect("an audit line is JSON"))
            .collect()
    }
}

/// The failure among some views, when there is one.
pub fn failure(views: &[View]) -> Option<&Failed> {
    views.iter().find_map(|view| match view {
        View::Failed(failed) => Some(failed),
        _ => None,
    })
}

/// A what from a text the tests know is valid.
pub fn what(text: &str) -> What {
    What::new(text).expect("a test's text is 1 to 1,000 bytes")
}

/// The character as a task's doer.
pub fn character() -> Doer {
    Doer::Character {
        model: String::from(CHARACTER),
    }
}

pub fn by(writer: Writer, change: Change) -> Entry {
    Entry {
        writer,
        at: at(),
        change,
    }
}

/// The character as the writer of an entry.
pub fn character_writer() -> Writer {
    Writer::Character(String::from(CHARACTER))
}

/// The person adds a task.
pub fn added(text: &str, doer: Doer) -> Entry {
    added_by(Writer::Person, text, doer)
}

/// Some writer adds a task.
pub fn added_by(writer: Writer, text: &str, doer: Doer) -> Entry {
    by(
        writer,
        Change::Add {
            terms: Terms {
                what: what(text),
                by: None,
            },
            done_when: DoneWhen::Person,
            doer,
        },
    )
}

/// The person drafts a task.
pub fn drafted(text: &str, doer: Doer) -> Entry {
    by(
        Writer::Person,
        Change::Draft {
            terms: Terms {
                what: what(text),
                by: None,
            },
            done_when: DoneWhen::Person,
            doer,
            evidence: None,
            author: None,
        },
    )
}

/// The task `from` waits on the task `to`.
pub fn waits(from: u64, to: u64) -> Entry {
    linked(from, Edge::WaitsOn, to)
}

/// The task `from` is part of the task `to`.
pub fn part_of(from: u64, to: u64) -> Entry {
    linked(from, Edge::PartOf, to)
}

fn linked(from: u64, kind: Edge, to: u64) -> Entry {
    by(
        Writer::Person,
        Change::Link {
            from: TaskId::numbered(from),
            kind,
            to: TaskId::numbered(to),
        },
    )
}

/// One side makes a move on a task.
pub fn moved(task: u64, side: Party, mv: Move) -> Entry {
    let writer = match side {
        Party::Requester => Writer::Person,
        Party::Performer => character_writer(),
    };
    by(
        writer,
        Change::Make {
            task: TaskId::numbered(task),
            by: side,
            mv,
        },
    )
}

/// The doer promises a task.
pub fn promised(task: u64) -> Entry {
    moved(task, Party::Performer, Move::Promise)
}

/// The doer reports a task done.
pub fn reported(task: u64, result: &str) -> Entry {
    by(
        character_writer(),
        Change::ReportDone {
            task: TaskId::numbered(task),
            result: what(result),
        },
    )
}

/// The three entries that take a task from requested to accepted.
pub fn finished(task: u64, result: &str) -> Vec<Entry> {
    vec![
        promised(task),
        reported(task, result),
        moved(task, Party::Requester, Move::Accept),
    ]
}

/// The doer counters with other terms.
pub fn countered(task: u64, offer: &str) -> Entry {
    by(
        character_writer(),
        Change::Counter {
            task: TaskId::numbered(task),
            offer: Terms {
                what: what(offer),
                by: None,
            },
        },
    )
}

/// The person sets a task's own priority.
pub fn priority(task: u64, priority: i64) -> Entry {
    by(
        Writer::Person,
        Change::OwnPriority {
            task: TaskId::numbered(task),
            priority: Some(priority),
        },
    )
}

/// A timer ran out on a task.
pub fn lapsed(task: u64) -> Entry {
    by(
        Writer::Person,
        Change::Lapse {
            task: TaskId::numbered(task),
        },
    )
}

/// The host's first record, in the core's protocol.
pub fn ready() -> FromHost {
    FromHost::Ready {
        versions: String::from("rig 0.47.0"),
    }
}

/// A question about reading a file.
pub fn read_file(path: &str) -> Question {
    Question::ReadFile {
        path: path.to_owned(),
    }
}

/// A question about writing a file.
pub fn write_file(path: &str, content: &str) -> Question {
    Question::WriteFile {
        path: path.to_owned(),
        content: content.to_owned(),
    }
}

/// A question about a file being there.
pub fn access(path: &str) -> Question {
    Question::Access {
        path: path.to_owned(),
    }
}

/// A question about sending an email with this body, and the subject `Hello`.
pub fn email(to: &str, body: &str) -> Question {
    Question::Email {
        to: vec![to.to_owned()],
        subject: String::from("Hello"),
        body: body.to_owned(),
    }
}

/// The arguments of the `email` tool call that asks [`email`].
pub fn email_args(to: &str, body: &str) -> Value {
    json!({ "to": [to], "subject": "Hello", "body": body })
}

/// A session entry in pi's format that carries one message.
pub fn message_entry(id: &str, message: Value) -> Value {
    json!({
        "type": "message",
        "id": id,
        "parentId": null,
        "timestamp": "2026-11-21T12:00:00.000Z",
        "message": message,
    })
}

/// A session entry for something the person said.
pub fn user_entry(text: &str) -> Value {
    message_entry("u1", json!({ "role": "user", "content": text }))
}

/// A session entry for something the character said.
pub fn assistant_entry(text: &str) -> Value {
    message_entry(
        "a1",
        json!({ "role": "assistant", "content": [{ "type": "text", "text": text }] }),
    )
}

/// A session entry for a tool the character called.
pub fn tool_call_entry(name: &str, arguments: Value) -> Value {
    message_entry(
        "a2",
        json!({
            "role": "assistant",
            "content": [{ "type": "toolCall", "id": "call-1", "name": name, "arguments": arguments }],
        }),
    )
}

/// A session entry for what a tool gave back.
pub fn tool_result_entry(text: &str) -> Value {
    message_entry("t1", tool_result(text))
}

/// A tool result as the loop's context holds it.
pub fn tool_result(text: &str) -> Value {
    json!({
        "role": "toolResult",
        "toolCallId": "call-1",
        "toolName": "read",
        "content": [{ "type": "text", "text": text }],
        "isError": false,
    })
}

/// A user message as the loop's context holds it.
pub fn user_message(text: &str) -> Value {
    json!({ "role": "user", "content": text })
}

/// A small generator of numbers from a fixed seed, for property-style tests.
pub struct Seeded(u64);

impl Seeded {
    /// A generator that always gives the same numbers for the same seed.
    pub fn new(seed: u64) -> Seeded {
        Seeded(seed)
    }

    /// The next number.
    pub fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    /// A number below `bound`, which is not 0.
    pub fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next()).unwrap_or(0) % bound
    }
}

/// Checks a value becomes exactly `json` and comes back equal.
pub fn round_trip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T, json: &Value) {
    assert_eq!(&serde_json::to_value(value).expect("it serializes"), json);
    let back: T = serde_json::from_value(json.clone()).expect("it deserializes");
    assert_eq!(&back, value);
}

/// Ports over fresh fakes, with these doer sources.
pub fn plain_ports(doers: Vec<Box<dyn thread_flow_ports::DoerSource + Send>>) -> Ports {
    Ports {
        store: Box::new(thread_flow_persistence::MemoryStore::new()),
        clock: Box::new(FixedClock::at_the_first_build()),
        files: Box::new(MemoryFiles::new()),
        host: Box::new(RecordingHost::new()),
        source: Box::new(thread_flow_service::fakes::InPlace::new(PathBuf::from(
            FOLDER,
        ))),
        runner: Box::new(thread_flow_service::fakes::FakeRunner::new()),
        forge: Box::new(FakeFolders::new()),
        doers,
        probe: Box::new(FakeProbe::new()),
        mail: Box::new(FakeMail::new()),
        notify: Box::new(FakeNotify::new()),
    }
}
