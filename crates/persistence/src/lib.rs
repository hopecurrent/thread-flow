// SPDX-License-Identifier: LicenseRef-Proprietary
//! How records are kept: the store port's two implementations, the fake
//! [`MemoryStore`] and the SQLite adapter in [`sqlite`], with the schema and
//! its migrations. The port itself is `thread_flow_ports::Store`. The fake and
//! the adapter pass one contract test (`specs/01-domain.md`, ADR 0009).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::time::SystemTime;

use thread_flow_domain::entry::Entry;
use thread_flow_domain::practice::Practice;
use thread_flow_domain::resource::{Kind, Resource};
use thread_flow_domain::usage::{ModelCall, fold, kept_from};

pub mod shape;
pub mod sqlite;

/// One request a [`MemoryStore`] got.
// A store takes one request at a time, and the entry's size costs nothing
// here; boxing it would add an allocation to every append.
#[allow(
    clippy::large_enum_variant,
    reason = "one request at a time; boxing the entry would add an allocation for nothing"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// [`Store::append`], with its entry.
    Append(Entry),
    /// [`Store::entries`].
    Entries,
    /// [`Store::keep_call`], with its call.
    KeepCall(ModelCall),
    /// [`Store::calls`], with the time they start at.
    Calls(SystemTime),
    /// [`Store::keep_setting`], with the name and the setting.
    KeepSetting(String, Vec<u8>),
    /// [`Store::setting`], with the name.
    Setting(String),
    /// [`Store::keep_resource`], with the resource.
    KeepResource(Resource),
    /// [`Store::resource`], with its kind and id.
    Resource(Kind, String),
    /// [`Store::resources`], with its kind.
    Resources(Kind),
    /// [`Store::remove_resource`], with its kind and id.
    RemoveResource(Kind, String),
    /// [`Store::keep_practice`], with the practice.
    KeepPractice(Practice),
    /// [`Store::practice`], with its workspace and id.
    Practice(String, String),
    /// [`Store::practices`], with its workspace.
    Practices(String),
    /// [`Store::remove_practice`], with its workspace and id.
    RemovePractice(String, String),
}

/// The fake store: it keeps entries in memory, never fails, and logs every
/// request it gets. Its fields are private, and piece 5 chooses them.
#[derive(Debug, Default)]
pub struct MemoryStore {
    kept: Vec<Entry>,
    calls: Vec<ModelCall>,
    settings: RefCell<BTreeMap<String, Vec<u8>>>,
    resources: BTreeMap<(Kind, String), Resource>,
    practices: BTreeMap<(String, String), Practice>,
    log: RefCell<Vec<Request>>,
}

impl MemoryStore {
    /// A store with no entry and no request.
    #[must_use]
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    /// Every request so far, in the order they came.
    #[must_use]
    pub fn requests(&self) -> Vec<Request> {
        self.log.borrow().clone()
    }
}

impl thread_flow_ports::Store for MemoryStore {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        self.log.get_mut().push(Request::Append(entry.clone()));
        self.kept.push(entry.clone());
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        self.log.borrow_mut().push(Request::Entries);
        Ok(self.kept.clone())
    }

    fn keep_call(&mut self, call: &ModelCall) -> io::Result<()> {
        self.log.get_mut().push(Request::KeepCall(call.clone()));
        self.calls.push(call.clone());
        let from = kept_from(call.at);
        let (old, kept): (Vec<ModelCall>, Vec<ModelCall>) =
            self.calls.drain(..).partition(|one| one.at < from);
        self.calls = fold(&old);
        self.calls.extend(kept);
        self.calls.sort_by_key(|one| one.at);
        Ok(())
    }

    fn calls(&self, since: SystemTime) -> io::Result<Vec<ModelCall>> {
        self.log.borrow_mut().push(Request::Calls(since));
        Ok(self
            .calls
            .iter()
            .filter(|one| one.at >= since)
            .cloned()
            .collect())
    }

    fn keep_setting(&mut self, name: &str, setting: &[u8]) -> io::Result<()> {
        self.log
            .get_mut()
            .push(Request::KeepSetting(name.to_owned(), setting.to_vec()));
        self.settings
            .get_mut()
            .insert(name.to_owned(), setting.to_vec());
        Ok(())
    }

    fn setting(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.log
            .borrow_mut()
            .push(Request::Setting(name.to_owned()));
        Ok(self.settings.borrow().get(name).cloned())
    }

    fn keep_resource(&mut self, resource: &Resource) -> io::Result<()> {
        resource.check()?;
        let taken = self.resources.values().any(|kept| {
            kept.kind == resource.kind && kept.name == resource.name && kept.id != resource.id
        });
        if taken {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a resource of this kind already has that name",
            ));
        }
        let mut kept = resource.clone();
        if let Some(before) = self.resources.get(&(resource.kind, resource.id.clone())) {
            kept.created_at = before.created_at;
        }
        self.resources
            .insert((resource.kind, resource.id.clone()), kept.clone());
        self.log.get_mut().push(Request::KeepResource(kept));
        Ok(())
    }

    fn resource(&self, kind: Kind, id: &str) -> io::Result<Option<Resource>> {
        self.log
            .borrow_mut()
            .push(Request::Resource(kind, id.to_owned()));
        Ok(self.resources.get(&(kind, id.to_owned())).cloned())
    }

    fn resources(&self, kind: Kind) -> io::Result<Vec<Resource>> {
        self.log.borrow_mut().push(Request::Resources(kind));
        let mut all: Vec<Resource> = self
            .resources
            .values()
            .filter(|resource| resource.kind == kind)
            .cloned()
            .collect();
        all.sort_by(|left, right| {
            left.name
                .cmp(&right.name)
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(all)
    }

    fn remove_resource(&mut self, kind: Kind, id: &str) -> io::Result<()> {
        self.resources.remove(&(kind, id.to_owned()));
        self.log
            .get_mut()
            .push(Request::RemoveResource(kind, id.to_owned()));
        Ok(())
    }

    fn keep_practice(&mut self, practice: &Practice) -> io::Result<()> {
        practice.check()?;
        let taken = self.practices.values().any(|kept| {
            kept.workspace == practice.workspace
                && kept.name == practice.name
                && kept.id != practice.id
        });
        if taken {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a practice in this workspace already has that name",
            ));
        }
        let mut kept = practice.clone();
        if let Some(before) = self
            .practices
            .get(&(practice.workspace.clone(), practice.id.clone()))
        {
            kept.created_at = before.created_at;
        }
        self.practices.insert(
            (practice.workspace.clone(), practice.id.clone()),
            kept.clone(),
        );
        self.log.get_mut().push(Request::KeepPractice(kept));
        Ok(())
    }

    fn practice(&self, workspace: &str, id: &str) -> io::Result<Option<Practice>> {
        self.log
            .borrow_mut()
            .push(Request::Practice(workspace.to_owned(), id.to_owned()));
        Ok(self
            .practices
            .get(&(workspace.to_owned(), id.to_owned()))
            .cloned())
    }

    fn practices(&self, workspace: &str) -> io::Result<Vec<Practice>> {
        self.log
            .borrow_mut()
            .push(Request::Practices(workspace.to_owned()));
        let mut all: Vec<Practice> = self
            .practices
            .values()
            .filter(|practice| practice.workspace == workspace)
            .cloned()
            .collect();
        all.sort_by(|left, right| {
            left.name
                .cmp(&right.name)
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(all)
    }

    fn remove_practice(&mut self, workspace: &str, id: &str) -> io::Result<()> {
        self.practices
            .remove(&(workspace.to_owned(), id.to_owned()));
        self.log
            .get_mut()
            .push(Request::RemovePractice(workspace.to_owned(), id.to_owned()));
        Ok(())
    }
}
