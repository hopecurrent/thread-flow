// SPDX-License-Identifier: LicenseRef-Proprietary
//! The core's ports: what it needs from outside itself and nothing more.
//! Every port is a trait object, picked once by the composition root, and each
//! has a fake in [`crate::fakes`]. The store's port is
//! `thread_flow::store::Store`.

use crate::host::ToHost;
use crate::resources::{ProviderProfile, ProviderTest};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The clock.
pub trait Clock {
    /// The time now.
    fn now(&self) -> SystemTime;
}

/// The device's files: the part of the platform port the core uses.
pub trait Files {
    /// The real place of `path`, with every `..` and every link followed, for
    /// a path that may not exist yet.
    ///
    /// # Errors
    ///
    /// When the device cannot say.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf>;

    /// The whole file.
    ///
    /// # Errors
    ///
    /// When the file is not there or the device refuses.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// The file's size in bytes.
    ///
    /// # Errors
    ///
    /// When the file is not there or the device refuses.
    fn size(&self, path: &Path) -> io::Result<u64>;

    /// Puts `bytes` in place of the file, making its folders.
    ///
    /// # Errors
    ///
    /// When the device refuses.
    fn write(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Adds `bytes` to the end of the file, making it and its folders.
    ///
    /// # Errors
    ///
    /// When the device refuses.
    fn append(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()>;
}

/// How a landing ended.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Landed {
    /// The card changed nothing, so nothing landed.
    Nothing,
    /// The change is on its target, and the scratch area is gone.
    Landed,
    /// The target moved under these files, relative to the source's root;
    /// the target and the scratch area are as they were.
    Conflict(Vec<PathBuf>),
}

/// A card's source: where its files come from, and where its change goes
/// The hub's adapter works in the person's
/// working folder in place, and keeps the defaults: opening, landing and
/// discarding do nothing, and no change is kept. An adapter that keeps a
/// card's work apart until it lands, such as the tests' fakes, overrides
/// them.
pub trait Source {
    /// Makes the card's own place, when the source keeps one and the card
    /// has none yet; keeps the one it has. In place, nothing.
    ///
    /// # Errors
    ///
    /// When the source or the device refuses.
    fn open(&mut self, _card: u64) -> io::Result<()> {
        Ok(())
    }

    /// Where the card reads `rel`, a path relative to the source's root.
    ///
    /// # Errors
    ///
    /// When the source or the device refuses.
    fn read_place(&self, card: u64, rel: &Path) -> io::Result<PathBuf>;

    /// Where the card writes `rel`: in place, where it reads it; a source
    /// that keeps the card's work apart gives a place inside it.
    ///
    /// # Errors
    ///
    /// When the source or the device refuses.
    fn write_place(&mut self, card: u64, rel: &Path) -> io::Result<PathBuf> {
        self.read_place(card, rel)
    }

    /// The entries of the folder `rel` as the card sees it: each name, a
    /// folder's with `/` after it, in order.
    ///
    /// # Errors
    ///
    /// When the folder is not there, or the source or the device refuses.
    fn list(&self, card: u64, rel: &Path) -> io::Result<Vec<String>>;

    /// Every file under the folder `rel` as the card sees it, relative to
    /// the source's root, in order; what the source ignores, such as a git
    /// repo's ignored files, left out.
    ///
    /// # Errors
    ///
    /// When the folder is not there, or the source or the device refuses.
    fn files(&self, card: u64, rel: &Path) -> io::Result<Vec<PathBuf>>;

    /// The folder where the card's whole tree is, for running a script in;
    /// none for a source that keeps only the changed files.
    fn workdir(&self, card: u64) -> Option<PathBuf>;

    /// The files the card changed, relative to the source's root, in order;
    /// in place, none, since what changed is for the person's own tools.
    ///
    /// # Errors
    ///
    /// When the source or the device refuses.
    fn changed(&self, _card: u64) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }

    /// Lands the card's change on its target as one batch, then deletes the
    /// card's own place. `what` is the card's work, for a source that keeps
    /// a message with each change. In place, nothing to land.
    ///
    /// # Errors
    ///
    /// When the source or the device refuses partway; a conflict is no
    /// error.
    fn land(&mut self, _card: u64, _what: &str) -> io::Result<Landed> {
        Ok(Landed::Nothing)
    }

    /// Deletes the card's own place; the source never changed. In place,
    /// nothing.
    ///
    /// # Errors
    ///
    /// When the device refuses.
    fn discard(&mut self, _card: u64) -> io::Result<()> {
        Ok(())
    }
}

/// Runs a card's local scripts: each in the card's scratch area,
/// in the sandbox, with no network, writing nowhere else. A run's end comes
/// back as an event, `crate::core::Event::Ran`.
pub trait Runner {
    /// Starts `words` in `folder` for question `id` of `card`'s run.
    ///
    /// # Errors
    ///
    /// When the script cannot start.
    fn start(&mut self, card: u64, id: u64, folder: &Path, words: &[String]) -> io::Result<()>;
}

/// Banty: everything thread-flow says to other people (`C-through-banty`).
pub trait Banty {
    /// Sends `text` to `to`.
    ///
    /// # Errors
    ///
    /// When the relay refuses or cannot be reached.
    fn send(&mut self, to: &str, text: &str) -> io::Result<()>;
}

/// The model host: the process that holds the model's turns. The core sends
/// through this port; what the host sends back arrives as events
/// (`crate::core::Event`).
pub trait ModelHost {
    /// Sends one record.
    ///
    /// # Errors
    ///
    /// When the host is not up, or the record does not fit a line.
    fn send(&mut self, message: &ToHost) -> io::Result<()>;
}

/// Who a doer is.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DoerId {
    /// The person.
    Person,
    /// One of the person's characters, by its name and the model it runs.
    /// The name is what a card's doer and an entry's writer carry for the
    /// character (`thread_flow::task::Doer::Character`), so the record finds it
    /// by name.
    Character {
        /// The character's name, as the cards show it.
        name: String,
        /// The model it runs, as the settings name it.
        model: String,
    },
}

impl DoerId {
    /// The doer a card holds when this one does it.
    #[must_use]
    pub fn task_doer(&self) -> thread_flow::task::Doer {
        match self {
            DoerId::Person => thread_flow::task::Doer::Person,
            DoerId::Character { name, .. } => thread_flow::task::Doer::Character {
                model: name.clone(),
            },
        }
    }

    /// A short name to show: `person`, or the character's name and model.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            DoerId::Person => String::from("person"),
            DoerId::Character { name, model } => format!("{name} ({model})"),
        }
    }
}

/// What a doer source says about one doer.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DoerInfo {
    /// Who it is.
    pub who: DoerId,
    /// What it says it can do: short texts a card's need may equal.
    pub capabilities: Vec<String>,
    /// Whether it meets every need whatever its capabilities say, as a
    /// person does.
    pub meets_every_need: bool,
    /// Whether it is free now.
    pub free_now: bool,
    /// What it costs, a relative number: 0 for the person, and the cheapest
    /// that can comes first.
    pub cost: f64,
}

/// Tests one provider profile against its host.
pub trait ProviderProbe: Send + Sync {
    /// Asks the host for its model list, with no completion.
    ///
    /// # Errors
    ///
    /// Words for a request that could not be made.
    fn test(&self, profile: &ProviderProfile) -> Result<ProviderTest, String>;
}

/// How many characters are at work, for a source that is free when a slot is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Slots {
    /// The characters at work now.
    pub at_work: usize,
    /// The most characters at work at once.
    pub most: usize,
}

impl Slots {
    /// Whether another character may start.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.at_work < self.most
    }
}

/// A source of doers: the person, the person's characters,
/// later Banty's contacts and others. A source that cannot be reached
/// gives no doer.
pub trait DoerSource {
    /// The doers this source knows, as they are now, in a steady order.
    fn doers(&self, slots: &Slots) -> Vec<DoerInfo>;
}
