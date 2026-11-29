// SPDX-License-Identifier: LicenseRef-Proprietary
//! The folder seam's fake: places, commits, pushes, merges, and observations
//! in memory, with one trouble class for each refusal a test needs
//! (`specs/06-resources.md`, `FOLD-*`).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use thread_flow_ports::folder::{
    Committed, Cursor, Fact, Folder, Head, Location, Merge, OutsideEvent, Place,
};
use thread_flow_service::resources::Folder as FolderBody;

/// What a test hands the fake as something that happened outside.
#[derive(Clone, Debug)]
pub enum Outside {
    /// A commit fact, as the folder's history reports it.
    Fact(Fact),
    /// A fact the core applies once.
    Event(OutsideEvent),
}

impl From<Fact> for Outside {
    fn from(fact: Fact) -> Outside {
        Outside::Fact(fact)
    }
}

impl From<OutsideEvent> for Outside {
    fn from(event: OutsideEvent) -> Outside {
        Outside::Event(event)
    }
}

/// A trouble the fake answers every call with, so a test can show what the
/// service does when the device says no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// A folder or a place that is not there.
    Missing,
    /// A document set, or a folder with no place root.
    Unsupported,
    /// A device that refuses.
    Refused,
}

impl Trouble {
    pub(crate) fn error(self, what: &str) -> io::Error {
        match self {
            Trouble::Missing => io::Error::new(io::ErrorKind::NotFound, what.to_owned()),
            Trouble::Unsupported => io::Error::new(io::ErrorKind::Unsupported, what.to_owned()),
            Trouble::Refused => io::Error::new(io::ErrorKind::PermissionDenied, what.to_owned()),
        }
    }
}

#[derive(Clone, Debug)]
struct FakeSetting {
    location: Location,
    remote: Option<String>,
    branch: String,
    place_root: Option<PathBuf>,
}

impl FakeSetting {
    fn where_and_remote(&self) -> (Location, Option<String>) {
        (self.location.clone(), self.remote.clone())
    }
}

/// What the fake holds, for a test that keeps a handle.
#[derive(Debug, Default)]
pub struct FakeState {
    folders: BTreeMap<String, FakeSetting>,
    places: BTreeMap<(String, u64), Place>,
    cards: BTreeMap<u64, String>,
    branches: BTreeMap<(String, u64), String>,
    /// The card and folder pairs with work to commit.
    changed: BTreeSet<(String, u64)>,
    /// Each folder and card's commits, in order.
    commits: BTreeMap<(String, u64), Vec<String>>,
    /// The `(folder, branch, sha)` merges that already landed.
    merged: BTreeSet<(String, String, String)>,
    /// The conflicts the next merge answers.
    conflicts: Vec<PathBuf>,
    /// What happened outside, by folder.
    facts: BTreeMap<String, Vec<Fact>>,
    /// The outside events, by folder, for the core's event seam.
    events: BTreeMap<String, Vec<OutsideEvent>>,
    /// The pushes the fake accepted.
    pushed: Vec<(String, u64, String, String)>,
    trouble: Option<Trouble>,
    next_sha: u64,
}

/// A folder seam over memory. A clone shares its state, so a test keeps a
/// handle after the service takes the fake.
#[derive(Clone, Debug, Default)]
pub struct FakeFolders {
    state: Arc<Mutex<FakeState>>,
}

/// The fake under its singular name.
pub type FakeFolder = FakeFolders;
/// The fake under the undertaking's word.
pub type FakeForge = FakeFolders;
/// The fake named for the places it hands out.
pub type FakePlaces = FakeFolders;

impl FakeFolders {
    /// A fake with no folder.
    #[must_use]
    pub fn new() -> FakeFolders {
        FakeFolders::default()
    }

    /// The state, for a test that looks at what the fake recorded.
    #[must_use]
    pub fn held(&self) -> Arc<Mutex<FakeState>> {
        Arc::clone(&self.state)
    }

    /// Registers a folder resource's body.
    ///
    /// # Errors
    ///
    /// Never; the body is read without looking at a device.
    pub fn register(&mut self, folder: &FolderBody) -> io::Result<()> {
        let place_root = folder
            .place_root
            .as_ref()
            .and_then(Location::path)
            .map(PathBuf::from);
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .folders
            .insert(
                folder.id.clone(),
                FakeSetting {
                    location: folder.location.clone(),
                    remote: folder.remote.clone(),
                    branch: folder.branch.clone(),
                    place_root,
                },
            );
        Ok(())
    }

    /// Registers a folder resource under its shorter name.
    ///
    /// # Errors
    ///
    /// Never.
    pub fn add(&mut self, folder: &FolderBody) -> io::Result<()> {
        self.register(folder)
    }

    /// Registers one folder by its parts.
    ///
    /// # Errors
    ///
    /// Never; the fake looks at no device.
    pub fn add_folder(
        &mut self,
        id: &str,
        location: impl Into<Location>,
        branch: &str,
        place_root: impl Into<Option<PathBuf>>,
    ) -> io::Result<()> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .folders
            .insert(
                id.to_owned(),
                FakeSetting {
                    location: location.into(),
                    remote: None,
                    branch: branch.to_owned(),
                    place_root: place_root.into(),
                },
            );
        Ok(())
    }

    /// Registers one folder that can host a place under `root`.
    ///
    /// # Errors
    ///
    /// Never.
    pub fn register_folder(
        &mut self,
        id: &str,
        location: impl Into<Location>,
        branch: &str,
        root: impl Into<PathBuf>,
    ) -> io::Result<()> {
        self.add_folder(id, location, branch, Some(root.into()))
    }

    /// Makes every call answer `trouble`.
    pub fn with_trouble(&self, trouble: Option<Trouble>) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .trouble = trouble;
    }

    /// Makes every call answer no folder.
    pub fn missing(&self) {
        self.with_trouble(Some(Trouble::Missing));
    }

    /// Makes every call answer a document set.
    pub fn unsupported(&self) {
        self.with_trouble(Some(Trouble::Unsupported));
    }

    /// Makes every call answer no.
    pub fn refuse(&self) {
        self.with_trouble(Some(Trouble::Refused));
    }

    /// Marks the place as holding a change, so the next commit answers a sha.
    pub fn change(&self, folder: &str, card: u64) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .changed
            .insert((folder.to_owned(), card));
    }

    /// Makes the next merge conflict on `paths`.
    pub fn conflict(&self, paths: Vec<PathBuf>) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .conflicts = paths;
    }

    /// Adds something that happened outside: a commit fact, or an outside
    /// event the core applies once.
    pub fn outside(&self, folder: &str, outside: impl Into<Outside>) {
        match outside.into() {
            Outside::Fact(fact) => {
                self.state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .facts
                    .entry(folder.to_owned())
                    .or_default()
                    .push(fact);
            }
            Outside::Event(event) => self.outside_in(folder, event),
        }
    }

    /// Adds an outside event the core applies once.
    pub fn outside_event(&self, event: OutsideEvent) {
        self.outside_in(&event.folder.clone(), event);
    }

    /// Adds an outside event to one folder.
    pub fn outside_in(&self, folder: &str, mut event: OutsideEvent) {
        event.folder = folder.to_owned();
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .events
            .entry(folder.to_owned())
            .or_default()
            .push(event);
    }

    /// Adds outside events to one folder, in order.
    pub fn outside_events(&self, folder: &str, events: impl IntoIterator<Item = OutsideEvent>) {
        for event in events {
            self.outside_in(folder, event);
        }
    }

    /// The same under the shorter name a test may use.
    pub fn event(&self, folder: &str, event: OutsideEvent) {
        self.outside_in(folder, event);
    }

    /// Every push the fake accepted, as `(folder, card, branch, sha)`.
    #[must_use]
    pub fn pushed(&self) -> Vec<(String, u64, String, String)> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pushed
            .clone()
    }

    /// Every `(folder, branch, sha)` that landed.
    #[must_use]
    pub fn merged(&self) -> Vec<(String, String, String)> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .merged
            .iter()
            .cloned()
            .collect()
    }

    fn check(&self) -> io::Result<()> {
        match self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .trouble
        {
            Some(trouble) => Err(trouble.error("the fake folder refused")),
            None => Ok(()),
        }
    }

    fn folder(&self, id: &str) -> io::Result<FakeSetting> {
        self.check()?;
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .folders
            .get(id)
            .cloned()
            .ok_or_else(|| Trouble::Missing.error(&format!("there is no folder {id}")))
    }

    fn place_of(&self, folder: &str, card: u64) -> io::Result<Place> {
        self.check()?;
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .places
            .get(&(folder.to_owned(), card))
            .cloned()
            .ok_or_else(|| {
                Trouble::Missing.error(&format!("the card {card} has no place in {folder}"))
            })
    }
}

/// The facts or events after `after`, and the cursor the next observation
/// starts at.
fn from_cursor<T: Clone>(all: &[T], after: Cursor) -> (Vec<T>, Cursor) {
    let total = u64::try_from(all.len()).unwrap_or(u64::MAX);
    let start = usize::try_from(after).unwrap_or(usize::MAX).min(all.len());
    (all.get(start..).unwrap_or(&[]).to_vec(), total)
}

impl Folder for FakeFolders {
    fn open(&mut self, folder: &str, rev: &str, card: u64) -> io::Result<Place> {
        let body = self.folder(folder)?;
        let _where = body.where_and_remote();
        let root = body.place_root.ok_or_else(|| {
            Trouble::Unsupported.error(&format!("the folder {folder} cannot host a place"))
        })?;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(other) = state.cards.get(&card)
            && other != folder
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("the card {card} already names the folder {other}"),
            ));
        }
        state.cards.insert(card.to_owned(), folder.to_owned());
        let key = (folder.to_owned(), card);
        if let Some(place) = state.places.get(&key) {
            return Ok(place.clone());
        }
        let branch = if rev.trim().is_empty() {
            body.branch.clone()
        } else {
            rev.to_owned()
        };
        let place = Place {
            root: Location::Local(root.join(card.to_string())),
            head: branch.clone(),
            branch: branch.clone(),
        };
        state.places.insert(key.clone(), place.clone());
        state.branches.insert(key, branch);
        Ok(place)
    }

    fn head(&self, folder: &str, card: u64) -> io::Result<Head> {
        let place = self.place_of(folder, card)?;
        Ok(Head {
            sha: place.head,
            branch: place.branch,
        })
    }

    fn commit(&mut self, folder: &str, card: u64, message: &str) -> io::Result<Committed> {
        self.place_of(folder, card)?;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (folder.to_owned(), card);
        if !state.changed.remove(&key) {
            return Ok(Committed::Nothing);
        }
        let n = state.next_sha;
        state.next_sha = state.next_sha.saturating_add(1);
        let sha = format!("sha-{folder}-{card}-{n}-{message}");
        state.commits.entry(key).or_default().push(sha.clone());
        if let Some(place) = state.places.get_mut(&(folder.to_owned(), card)) {
            place.head = sha.clone();
        }
        Ok(Committed::Sha(sha))
    }

    fn push(&mut self, folder: &str, card: u64, branch: &str, sha: &str) -> io::Result<()> {
        let body = self.folder(folder)?;
        if branch.trim().is_empty() || branch == body.branch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("the default branch {} is not pushed", body.branch),
            ));
        }
        if branch.starts_with('+') || sha.starts_with('+') {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "a force push is refused",
            ));
        }
        self.place_of(folder, card)?;
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pushed
            .push((folder.to_owned(), card, branch.to_owned(), sha.to_owned()));
        Ok(())
    }

    fn merge(&mut self, folder: &str, branch: &str, sha: &str) -> io::Result<Merge> {
        let _body = self.folder(folder)?;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.conflicts.is_empty() {
            return Ok(Merge::Conflict(std::mem::take(&mut state.conflicts)));
        }
        let key = (folder.to_owned(), branch.to_owned(), sha.to_owned());
        if !state.merged.insert(key) {
            return Ok(Merge::Already);
        }
        Ok(Merge::Done)
    }

    fn forget(&mut self, folder: &str, card: u64) -> io::Result<()> {
        let _body = self.folder(folder)?;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.places.remove(&(folder.to_owned(), card));
        state
            .cards
            .retain(|named, other| *named != card || other != folder);
        Ok(())
    }

    fn observe(&mut self, folder: &str, after: Cursor) -> io::Result<(Vec<Fact>, Cursor)> {
        let _body = self.folder(folder)?;
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let all = state.facts.get(folder).cloned().unwrap_or_default();
        Ok(from_cursor(&all, after))
    }

    fn observe_events(
        &mut self,
        folder: &str,
        after: Cursor,
    ) -> io::Result<(Vec<OutsideEvent>, Cursor)> {
        let _body = self.folder(folder)?;
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let all = state.events.get(folder).cloned().unwrap_or_default();
        if all.is_empty() {
            let facts = state.facts.get(folder).cloned().unwrap_or_default();
            let (facts, next) = from_cursor(&facts, after);
            let events = facts
                .into_iter()
                .map(|fact| {
                    let sha = fact.sha.clone();
                    OutsideEvent::new(folder, sha, fact.into())
                })
                .collect();
            return Ok((events, next));
        }
        Ok(from_cursor(&all, after))
    }
}
