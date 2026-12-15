// SPDX-License-Identifier: LicenseRef-Proprietary
//! A fake for every port, beside the ports. Each fake logs every
//! request, and each can be told to refuse, so a test can show what the core
//! does when the device says no.

use std::sync::{Arc, Mutex, PoisonError};

use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};
use thread_flow_ports::host::ToHost;
use thread_flow_ports::{
    Banty, Clock, DoerInfo, DoerSource, Files, Landed, ModelHost, Runner, Slots, Source,
};

/// A clock that stands still until it is moved.
#[derive(Debug)]
pub struct FixedClock {
    now: Mutex<SystemTime>,
}

impl FixedClock {
    /// A clock that says `now`.
    #[must_use]
    pub fn new(now: SystemTime) -> FixedClock {
        FixedClock {
            now: Mutex::new(now),
        }
    }

    /// A clock at 2026-11-21T12:00:00Z, the day of the first build.
    #[must_use]
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "the fixed date is a constant well inside SystemTime's range"
    )]
    pub fn at_the_first_build() -> FixedClock {
        FixedClock::new(SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_262_400))
    }

    /// Moves the clock on.
    pub fn tick(&self, by: Duration) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(moved) = now.checked_add(by) {
            *now = moved;
        }
    }
}

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One request a fake device saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRequest {
    /// [`Files::resolve`].
    Resolve(PathBuf),
    /// [`Files::read`].
    Read(PathBuf),
    /// [`Files::size`].
    Size(PathBuf),
    /// [`Files::write`].
    Write(PathBuf),
    /// [`Files::append`].
    Append(PathBuf),
}

/// What a fake device holds, shared so a test keeps a handle after the core
/// takes the fake.
#[derive(Debug, Default)]
pub struct Disk {
    files: BTreeMap<PathBuf, Vec<u8>>,
    links: BTreeMap<PathBuf, PathBuf>,
    refused: Vec<PathBuf>,
    log: Vec<FileRequest>,
}

/// A device's files, in memory.
#[derive(Clone, Debug, Default)]
pub struct MemoryFiles {
    disk: Arc<Mutex<Disk>>,
}

impl MemoryFiles {
    /// An empty device.
    #[must_use]
    pub fn new() -> MemoryFiles {
        MemoryFiles::default()
    }

    /// Puts a file on the device, as a test's starting state.
    pub fn put(&self, path: &str, bytes: &[u8]) {
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .files
            .insert(PathBuf::from(path), bytes.to_vec());
    }

    /// Makes `link` a link to `target`, as a symbolic link is.
    pub fn link(&self, link: &str, target: &str) {
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .links
            .insert(PathBuf::from(link), PathBuf::from(target));
    }

    /// Makes the device refuse every step on `path` from now on.
    pub fn refuse(&self, path: &str) {
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .refused
            .push(PathBuf::from(path));
    }

    /// The file's bytes, when the device holds it.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .files
            .get(Path::new(path))
            .cloned()
    }

    /// The file as text; empty when the device does not hold it.
    #[must_use]
    pub fn text(&self, path: &str) -> String {
        String::from_utf8_lossy(&self.get(path).unwrap_or_default()).into_owned()
    }

    /// Every file the device holds, with its path.
    #[must_use]
    pub fn all(&self) -> Vec<(PathBuf, Vec<u8>)> {
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .files
            .iter()
            .map(|(path, bytes)| (path.clone(), bytes.clone()))
            .collect()
    }

    /// Every request so far.
    #[must_use]
    pub fn requests(&self) -> Vec<FileRequest> {
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .log
            .clone()
    }

    fn step(&self, request: FileRequest, path: &Path) -> io::Result<()> {
        let mut disk = self.disk.lock().unwrap_or_else(PoisonError::into_inner);
        disk.log.push(request);
        if disk.refused.iter().any(|r| r == path) {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the device refused",
            ))
        } else {
            Ok(())
        }
    }
}

/// Resolves `.` and `..` in a path without looking at any device.
#[must_use]
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

impl Files for MemoryFiles {
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        self.step(FileRequest::Resolve(path.to_path_buf()), path)?;
        let disk = self.disk.lock().unwrap_or_else(PoisonError::into_inner);
        let mut real = PathBuf::new();
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    real.pop();
                }
                other => {
                    real.push(other);
                    // A link is followed where it stands, so a `..` after it
                    // leaves the link's target.
                    // A link may lead to a link; forty is where a real
                    // system gives up on a loop.
                    for _ in 0..40 {
                        match disk.links.get(&real) {
                            Some(target) => real = normalize(target),
                            None => break,
                        }
                    }
                }
            }
        }
        Ok(real)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.step(FileRequest::Read(path.to_path_buf()), path)?;
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .files
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))
    }

    fn size(&self, path: &Path) -> io::Result<u64> {
        self.step(FileRequest::Size(path.to_path_buf()), path)?;
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .files
            .get(path)
            .map(|bytes| bytes.len() as u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))
    }

    fn write(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.step(FileRequest::Write(path.to_path_buf()), path)?;
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .files
            .insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn append(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.step(FileRequest::Append(path.to_path_buf()), path)?;
        self.disk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .files
            .entry(path.to_path_buf())
            .or_default()
            .extend_from_slice(bytes);
        Ok(())
    }
}

/// What a fake relay saw, shared with the test.
#[derive(Debug, Default)]
pub struct Relay {
    sent: Vec<(String, String)>,
    down: bool,
}

/// Banty, wholly faked: a relay that logs and sends nothing anywhere.
#[derive(Clone, Debug, Default)]
pub struct FakeBanty {
    relay: Arc<Mutex<Relay>>,
}

impl FakeBanty {
    /// A relay that accepts everything.
    #[must_use]
    pub fn new() -> FakeBanty {
        FakeBanty::default()
    }

    /// Every message sent so far, as (to, text).
    #[must_use]
    pub fn sent(&self) -> Vec<(String, String)> {
        self.relay
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .sent
            .clone()
    }

    /// Makes the relay refuse from now on.
    pub fn go_down(&self) {
        self.relay
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .down = true;
    }
}

impl Banty for FakeBanty {
    fn send(&mut self, to: &str, text: &str) -> io::Result<()> {
        let mut relay = self.relay.lock().unwrap_or_else(PoisonError::into_inner);
        if relay.down {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the relay is down",
            ));
        }
        relay.sent.push((to.to_owned(), text.to_owned()));
        Ok(())
    }
}

/// What a fake host was sent, shared with the test.
#[derive(Debug, Default)]
pub struct Sent {
    records: Vec<ToHost>,
    down: bool,
}

/// A model host that records what it is sent and runs no model. A test plays
/// the host's side by handing the core the events a host would send.
#[derive(Clone, Debug, Default)]
pub struct RecordingHost {
    sent: Arc<Mutex<Sent>>,
}

impl RecordingHost {
    /// A host that accepts every record.
    #[must_use]
    pub fn new() -> RecordingHost {
        RecordingHost::default()
    }

    /// Every record sent so far.
    #[must_use]
    pub fn records(&self) -> Vec<ToHost> {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .records
            .clone()
    }

    /// Takes the records sent so far, leaving none.
    #[must_use]
    pub fn take(&self) -> Vec<ToHost> {
        std::mem::take(
            &mut self
                .sent
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .records,
        )
    }

    /// Makes the host refuse every record from now on, as a host that died.
    pub fn go_down(&self) {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .down = true;
    }
}

impl ModelHost for RecordingHost {
    fn send(&mut self, message: &ToHost) -> io::Result<()> {
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        if sent.down {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the host is not up",
            ));
        }
        sent.records.push(message.clone());
        Ok(())
    }
}

/// What the fake source holds: each card's changed files, and every call.
#[derive(Debug, Default)]
pub struct Sourced {
    /// The cards with a scratch area, and the files each changed.
    pub cards: BTreeMap<u64, Vec<PathBuf>>,
    /// Every call, as `open 3`, `land 3`, `discard 3`.
    pub calls: Vec<String>,
    /// Files that conflict at the next landing.
    pub conflict: Vec<PathBuf>,
    /// Whether every call fails, as a device that refuses.
    pub broken: bool,
    /// The files every card sees, relative to the root, besides its own.
    pub seen: Vec<PathBuf>,
    /// The place each card was told to work in, when a run opened one.
    pub roots: BTreeMap<u64, PathBuf>,
}

/// A source in memory: a card's scratch area is the folder `/scratch/N`, a
/// read finds the card's own copy first, and the target can be made to
/// move under a file, so a landing conflicts.
#[derive(Clone, Debug)]
pub struct FakeSource {
    root: PathBuf,
    held: Arc<Mutex<Sourced>>,
}

impl FakeSource {
    /// A source over `root`.
    #[must_use]
    pub fn new(root: PathBuf) -> FakeSource {
        FakeSource {
            root,
            held: Arc::new(Mutex::new(Sourced::default())),
        }
    }

    /// The card's scratch area.
    #[must_use]
    pub fn scratch(card: u64) -> PathBuf {
        PathBuf::from(format!("/scratch/{card}"))
    }

    /// What the source holds, to look at or to change.
    #[must_use]
    pub fn held(&self) -> Arc<Mutex<Sourced>> {
        Arc::clone(&self.held)
    }

    fn call(&self, what: &str, card: u64) -> io::Result<()> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.calls.push(format!("{what} {card}"));
        if held.broken {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused"));
        }
        Ok(())
    }
}

impl FakeSource {
    /// The place a card was told to work in, when a run opened one.
    fn place_of(&self, card: u64) -> Option<PathBuf> {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .roots
            .get(&card)
            .cloned()
    }
}

impl Source for FakeSource {
    fn start_in(&mut self, card: u64, root: &Path) -> io::Result<()> {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .roots
            .insert(card, root.to_path_buf());
        Ok(())
    }

    fn open(&mut self, card: u64) -> io::Result<()> {
        self.call("open", card)?;
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cards
            .entry(card)
            .or_default();
        Ok(())
    }

    fn read_place(&self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        self.call("read", card)?;
        if let Some(place) = self.place_of(card) {
            return Ok(place.join(rel));
        }
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let own = held
            .cards
            .get(&card)
            .is_some_and(|files| files.iter().any(|file| file == rel));
        Ok(if own {
            FakeSource::scratch(card).join(rel)
        } else {
            self.root.join(rel)
        })
    }

    fn write_place(&mut self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        self.call("write", card)?;
        {
            let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            let files = held.cards.entry(card).or_default();
            if !files.iter().any(|file| file == rel) {
                files.push(rel.to_path_buf());
                files.sort();
            }
        }
        Ok(self
            .place_of(card)
            .unwrap_or_else(|| FakeSource::scratch(card))
            .join(rel))
    }

    fn list(&self, card: u64, rel: &Path) -> io::Result<Vec<String>> {
        let mut names: Vec<String> = self
            .files(card, rel)?
            .iter()
            .filter_map(|file| {
                let under = file.strip_prefix(rel).ok()?;
                let mut parts = under.components();
                let first = parts.next()?.as_os_str().to_string_lossy().into_owned();
                Some(if parts.next().is_some() {
                    format!("{first}/")
                } else {
                    first
                })
            })
            .collect();
        names.sort();
        names.dedup();
        Ok(names)
    }

    fn files(&self, card: u64, rel: &Path) -> io::Result<Vec<PathBuf>> {
        self.call("files", card)?;
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found: Vec<PathBuf> = held
            .seen
            .iter()
            .chain(held.cards.get(&card).into_iter().flatten())
            .filter(|file| file.starts_with(rel))
            .cloned()
            .collect();
        found.sort();
        found.dedup();
        Ok(found)
    }

    fn workdir(&self, card: u64) -> Option<PathBuf> {
        Some(
            self.place_of(card)
                .unwrap_or_else(|| FakeSource::scratch(card)),
        )
    }

    fn changed(&self, card: u64) -> io::Result<Vec<PathBuf>> {
        self.call("changed", card)?;
        Ok(self
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cards
            .get(&card)
            .cloned()
            .unwrap_or_default())
    }

    fn land(&mut self, card: u64, _message: &str) -> io::Result<Landed> {
        self.call("land", card)?;
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if !held.conflict.is_empty() {
            return Ok(Landed::Conflict(held.conflict.clone()));
        }
        let files = held.cards.remove(&card).unwrap_or_default();
        Ok(if files.is_empty() {
            Landed::Nothing
        } else {
            Landed::Landed(format!("source-{card}"))
        })
    }

    fn discard(&mut self, card: u64) -> io::Result<()> {
        self.call("discard", card)?;
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cards
            .remove(&card);
        Ok(())
    }
}

/// A source in place with no device: every step on the working folder
/// itself, and the port's defaults, for a test about something else.
#[derive(Clone, Debug)]
pub struct InPlace {
    root: PathBuf,
    roots: Arc<Mutex<BTreeMap<u64, PathBuf>>>,
}

impl InPlace {
    /// The source over `root`, the working folder.
    #[must_use]
    pub fn new(root: PathBuf) -> InPlace {
        InPlace {
            root,
            roots: Arc::default(),
        }
    }

    fn root_of(&self, card: u64) -> PathBuf {
        self.roots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&card)
            .cloned()
            .unwrap_or_else(|| self.root.clone())
    }
}

impl Source for InPlace {
    fn start_in(&mut self, card: u64, root: &Path) -> io::Result<()> {
        self.roots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(card, root.to_path_buf());
        Ok(())
    }

    fn read_place(&self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        Ok(self.root_of(card).join(rel))
    }

    /// Lists nothing: the tests over this source are about other things.
    fn list(&self, _card: u64, _rel: &Path) -> io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// Finds nothing, as [`InPlace::list`].
    fn files(&self, _card: u64, _rel: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }

    /// The working folder, where a card's scripts run, as the program's
    /// own source in place has it.
    fn workdir(&self, card: u64) -> Option<PathBuf> {
        Some(self.root_of(card))
    }
}

/// One start the fake runner was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    /// The card.
    pub card: u64,
    /// The question's id.
    pub id: u64,
    /// Where.
    pub folder: PathBuf,
    /// The program and its arguments.
    pub words: Vec<String>,
}

/// A runner that records each start and runs nothing; a test hands the
/// core the end it wants as an event. It can be told to refuse.
#[derive(Clone, Debug, Default)]
pub struct FakeRunner {
    started: Arc<Mutex<Vec<Started>>>,
    refuses: Arc<Mutex<bool>>,
}

impl FakeRunner {
    /// A runner that starts everything.
    #[must_use]
    pub fn new() -> FakeRunner {
        FakeRunner::default()
    }

    /// Every start so far.
    #[must_use]
    pub fn started(&self) -> Vec<Started> {
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Makes every start fail from now on.
    pub fn refuse(&self) {
        *self.refuses.lock().unwrap_or_else(PoisonError::into_inner) = true;
    }
}

impl Runner for FakeRunner {
    fn start(&mut self, card: u64, id: u64, folder: &Path, words: &[String]) -> io::Result<()> {
        if *self.refuses.lock().unwrap_or_else(PoisonError::into_inner) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused"));
        }
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Started {
                card,
                id,
                folder: folder.to_path_buf(),
                words: words.to_vec(),
            });
        Ok(())
    }
}

/// A doer source that gives the doers it was told to, and logs the slots it
/// was asked with.
#[derive(Clone, Debug, Default)]
pub struct FakeDoers {
    doers: Arc<Mutex<Vec<DoerInfo>>>,
    asked: Arc<Mutex<Vec<Slots>>>,
}

impl FakeDoers {
    /// A source that knows `doers`.
    #[must_use]
    pub fn new(doers: Vec<DoerInfo>) -> FakeDoers {
        FakeDoers {
            doers: Arc::new(Mutex::new(doers)),
            asked: Arc::default(),
        }
    }

    /// Changes the doers it knows, as a source's doers change.
    pub fn set(&self, doers: Vec<DoerInfo>) {
        *self.doers.lock().unwrap_or_else(PoisonError::into_inner) = doers;
    }

    /// The slots of every ask so far.
    #[must_use]
    pub fn asked(&self) -> Vec<Slots> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl DoerSource for FakeDoers {
    fn doers(&self, slots: &Slots) -> Vec<DoerInfo> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(*slots);
        self.doers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A provider probe that always answers, and records the profiles tested.
#[derive(Debug, Default)]
pub struct FakeProbe {
    tested: std::sync::Mutex<Vec<String>>,
}

impl FakeProbe {
    /// A probe with nothing tested.
    #[must_use]
    pub fn new() -> FakeProbe {
        FakeProbe::default()
    }

    /// The provider ids tested so far, in order.
    #[must_use]
    pub fn tested(&self) -> Vec<String> {
        self.tested
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl crate::probe::ProviderProbe for FakeProbe {
    fn test(
        &self,
        profile: &crate::resources::ProviderProfile,
    ) -> Result<crate::resources::ProviderTest, String> {
        self.tested
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(profile.id.clone());
        Ok(crate::resources::ProviderTest {
            ok: true,
            text: String::from("the fake answered"),
            at: String::from("1970-01-01T00:00:00Z"),
        })
    }

    fn key(&self, _profile: &crate::resources::ProviderProfile) -> thread_flow_protocol::KeyState {
        thread_flow_protocol::KeyState::None
    }
}

/// A mail port that answers from threads kept in memory.
#[derive(Clone, Debug, Default)]
pub struct FakeMail {
    threads: Arc<Mutex<Vec<(String, thread_flow_ports::Thread)>>>,
    tested: Arc<Mutex<Vec<String>>>,
    sent: Arc<Mutex<Vec<(String, thread_flow_ports::Draft)>>>,
}

impl FakeMail {
    /// A mail port with no thread.
    #[must_use]
    pub fn new() -> FakeMail {
        FakeMail::default()
    }

    /// Adds one thread to `account`.
    pub fn add(&self, account: &str, thread: thread_flow_ports::Thread) {
        self.threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((account.to_owned(), thread));
    }

    /// The mailboxes tested so far.
    #[must_use]
    pub fn tested(&self) -> Vec<String> {
        self.tested
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The drafts sent so far, as the account's id and the draft.
    #[must_use]
    pub fn sent(&self) -> Vec<(String, thread_flow_ports::Draft)> {
        self.sent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Adds one message to a thread, as a reply that arrived.
    ///
    /// # Errors
    ///
    /// Words when the account or the thread is not there.
    pub fn reply(
        &self,
        account: &str,
        id: &str,
        message: thread_flow_ports::Message,
    ) -> Result<(), String> {
        let mut threads = self
            .threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let found = threads
            .iter_mut()
            .find(|(account_id, thread)| account_id == account && thread.id == id)
            .ok_or_else(|| format!("the fake mailbox {account} has no thread {id}"))?;
        found.1.messages.push(message);
        Ok(())
    }
}

impl thread_flow_ports::Mail for FakeMail {
    fn threads(
        &self,
        account: &thread_flow_ports::MailAccount,
    ) -> Result<Vec<thread_flow_ports::ThreadSummary>, String> {
        let mut all: Vec<thread_flow_ports::ThreadSummary> = self
            .threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|(id, _)| id == &account.id)
            .map(|(_, thread)| thread_flow_ports::ThreadSummary {
                id: thread.id.clone(),
                subject: thread.subject.clone(),
                participants: thread.participants.clone(),
                at: thread
                    .messages
                    .last()
                    .map_or_else(String::new, |message| message.at.clone()),
                messages: thread.messages.len(),
                unread: false,
            })
            .collect();
        all.sort_by(|a, b| b.at.cmp(&a.at));
        Ok(all)
    }

    fn thread(
        &self,
        account: &thread_flow_ports::MailAccount,
        id: &str,
    ) -> Result<thread_flow_ports::Thread, String> {
        self.threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|(account_id, thread)| account_id == &account.id && thread.id == id)
            .map(|(_, thread)| thread.clone())
            .ok_or_else(|| format!("the mailbox {} has no thread {id}", account.id))
    }

    fn test(&self, account: &thread_flow_ports::MailAccount) -> Result<String, String> {
        self.tested
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(account.id.clone());
        Ok(String::from("the fake mailbox answered"))
    }

    fn send(
        &self,
        account: &thread_flow_ports::MailAccount,
        draft: &thread_flow_ports::Draft,
    ) -> Result<String, String> {
        draft.check()?;
        self.sent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((account.id.clone(), draft.clone()));
        Ok(draft.message_id.clone())
    }
}

/// What a test's wrapper was told, in order.
#[derive(Clone, Debug, Default)]
pub struct FakeNotify {
    shown: Arc<Mutex<Vec<thread_flow_ports::Notice>>>,
}

impl FakeNotify {
    /// A wrapper that has shown nothing yet.
    #[must_use]
    pub fn new() -> FakeNotify {
        FakeNotify::default()
    }

    /// Every notice shown, in order, with a free one among them.
    #[must_use]
    pub fn notices(&self) -> Vec<thread_flow_ports::Notice> {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The notices under the name a reader may use.
    #[must_use]
    pub fn shown(&self) -> Vec<thread_flow_ports::Notice> {
        self.notices()
    }

    /// The notices under another name a test may use.
    #[must_use]
    pub fn notified(&self) -> Vec<thread_flow_ports::Notice> {
        self.notices()
    }

    /// Every notice, taking them out of the recorder.
    #[must_use]
    pub fn take(&self) -> Vec<thread_flow_ports::Notice> {
        std::mem::take(&mut *self.shown.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Every card freed, in order.
    #[must_use]
    pub fn frees(&self) -> Vec<thread_flow_ports::Free> {
        self.notices()
            .into_iter()
            .filter(thread_flow_ports::Notice::is_free)
            .map(|notice| thread_flow_ports::Free { card: notice.card })
            .collect()
    }

    /// The cards freed, under the shorter name.
    #[must_use]
    pub fn freed(&self) -> Vec<u64> {
        self.frees().into_iter().map(|free| free.card).collect()
    }

    /// The notices that ask the person to act, without the free ones.
    #[must_use]
    pub fn raised(&self) -> Vec<thread_flow_ports::Notice> {
        self.notices()
            .into_iter()
            .filter(|notice| !notice.is_free())
            .collect()
    }

    /// Forgets every notice, as a restart's baseline does.
    pub fn clear(&self) {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

impl thread_flow_ports::Notify for FakeNotify {
    fn show(&mut self, notice: &thread_flow_ports::Notice) {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(notice.clone());
    }
}
