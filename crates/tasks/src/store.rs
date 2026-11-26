// SPDX-License-Identifier: LicenseRef-Proprietary
//! The local store: the port through which the core keeps a person's entries.
//! The port is a trait object, as every port is. The fake, [`MemoryStore`],
//! sits beside it and logs every request it gets (the spec's `D-fake-per-port`).
//! The adapter for SQLite is [`sqlite`]. The fake and the adapter pass one
//! contract test.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;

use crate::entry::Entry;
use crate::resource::{Kind, Resource};

pub mod sqlite;

/// Where entries are kept. A store only ever adds; it checks nothing about
/// what an entry changes.
pub trait Store {
    /// Keeps `entry` after every entry already kept. When the store cannot
    /// keep it, the store stays as it was.
    fn append(&mut self, entry: &Entry) -> io::Result<()>;

    /// Every entry kept, in the order appended, each equal to the entry that
    /// was appended.
    fn entries(&self) -> io::Result<Vec<Entry>>;

    /// Keeps `setting` under `name`, in place of whatever `name` held. A name
    /// the store never held gains the setting. A setting is the person's, not
    /// an entry: it holds now, and nothing reads it back as history. A store
    /// that keeps no setting keeps this default, and the contract test holds
    /// it to keeping none.
    fn keep_setting(&mut self, _name: &str, _setting: &[u8]) -> io::Result<()> {
        Ok(())
    }

    /// What `name` holds, when the store keeps it. A store that keeps no
    /// setting answers none.
    fn setting(&self, _name: &str) -> io::Result<Option<Vec<u8>>> {
        Ok(None)
    }

    /// Keeps `resource`, replacing the resource of the same kind and id. A
    /// store that keeps no resource keeps this default.
    fn keep_resource(&mut self, _resource: &Resource) -> io::Result<()> {
        Ok(())
    }

    /// The resource of one kind and id, when the store keeps it.
    fn resource(&self, _kind: Kind, _id: &str) -> io::Result<Option<Resource>> {
        Ok(None)
    }

    /// Every resource of one kind, in the order of its name.
    fn resources(&self, _kind: Kind) -> io::Result<Vec<Resource>> {
        Ok(Vec::new())
    }

    /// Removes one resource by kind and id. A store that keeps no resource
    /// keeps this default.
    fn remove_resource(&mut self, _kind: Kind, _id: &str) -> io::Result<()> {
        Ok(())
    }
}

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
}

/// The fake store: it keeps entries in memory, never fails, and logs every
/// request it gets. Its fields are private, and piece 5 chooses them.
#[derive(Debug, Default)]
pub struct MemoryStore {
    kept: Vec<Entry>,
    settings: RefCell<BTreeMap<String, Vec<u8>>>,
    resources: BTreeMap<(Kind, String), Resource>,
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

impl Store for MemoryStore {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        self.log.get_mut().push(Request::Append(entry.clone()));
        self.kept.push(entry.clone());
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        self.log.borrow_mut().push(Request::Entries);
        Ok(self.kept.clone())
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
}
