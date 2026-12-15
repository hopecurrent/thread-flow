// SPDX-License-Identifier: LicenseRef-Proprietary
//! The store port: where entries, settings, and resources are kept. A store
//! only ever adds an entry and checks nothing about what it changes.

use std::io;
use std::time::SystemTime;

use thread_flow_domain::entry::Entry;
use thread_flow_domain::practice::Practice;
use thread_flow_domain::resource::{Kind, Resource};
use thread_flow_domain::usage::ModelCall;

/// Where entries are kept. A store only ever adds; it checks nothing about
/// what an entry changes.
pub trait Store {
    /// Keeps `entry` after every entry already kept. When the store cannot
    /// keep it, the store stays as it was.
    fn append(&mut self, entry: &Entry) -> io::Result<()>;

    /// Every entry kept, in the order appended, each equal to the entry that
    /// was appended.
    fn entries(&self) -> io::Result<Vec<Entry>>;

    /// Keeps one model call, and folds the calls of each day before
    /// [`thread_flow_domain::usage::kept_from`] that call's time into one
    /// total a day, both or neither. A store that keeps no call refuses,
    /// since a call nobody counted would not count toward the daily limit.
    fn keep_call(&mut self, _call: &ModelCall) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this store keeps no model call",
        ))
    }

    /// Every model call and day's total at `since` or after it, in the order
    /// of their times.
    fn calls(&self, _since: SystemTime) -> io::Result<Vec<ModelCall>> {
        Ok(Vec::new())
    }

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

    /// Keeps `practice` in its workspace. A store without practices keeps
    /// nothing and returns no practice.
    fn keep_practice(&mut self, _practice: &Practice) -> io::Result<()> {
        Ok(())
    }

    /// The practice of this id in this workspace, when the store has one.
    fn practice(&self, _workspace: &str, _id: &str) -> io::Result<Option<Practice>> {
        Ok(None)
    }

    /// Every practice in this workspace, in the order of their names.
    fn practices(&self, _workspace: &str) -> io::Result<Vec<Practice>> {
        Ok(Vec::new())
    }

    /// Removes the practice of this id in this workspace. A store without
    /// the practice removes nothing.
    fn remove_practice(&mut self, _workspace: &str, _id: &str) -> io::Result<()> {
        Ok(())
    }
}
