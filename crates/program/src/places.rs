// SPDX-License-Identifier: LicenseRef-Proprietary
//! The places a card read and wrote, kept by the source that hands them out,
//! the way the trace keeps a line for every call. The source port asks
//! nothing new and answers nothing new: the adapter records as it works, and
//! a reader takes the handle (the owner, Nov 25: "we just want an adapter on
//! our read/write function… it's kind of like logging").
//!
//! What a reader does with the places is that reader's own. A later lane
//! notices a card that reads or writes more than it should; nothing here
//! decides that.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// The places one card's work read and wrote, relative to the source's
/// root, each once and in the order it first came in. A place the work both
/// read and wrote is a write, and sits in `wrote` alone, since the write is
/// what a later reader asks after.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    /// The places the work read.
    pub read: Vec<PathBuf>,
    /// The places the work wrote.
    pub wrote: Vec<PathBuf>,
}

impl Places {
    /// Whether the work read and wrote nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.read.is_empty() && self.wrote.is_empty()
    }
}

/// What every card's work read and wrote so far. It holds places in memory
/// only, for the run of the program; a clone shares them, so the wrapper
/// goes into the core and the reader keeps the handle.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    cards: Arc<Mutex<BTreeMap<u64, Places>>>,
}

impl Recorder {
    /// A recorder with nothing in it yet.
    #[must_use]
    pub fn new() -> Recorder {
        Recorder::default()
    }

    /// The places the card's work read and wrote so far.
    #[must_use]
    pub fn of(&self, card: u64) -> Places {
        self.cards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&card)
            .cloned()
            .unwrap_or_default()
    }

    /// Every card the recorder holds a place for, in order.
    #[must_use]
    pub fn cards(&self) -> Vec<u64> {
        self.cards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .copied()
            .collect()
    }

    /// Notes that the card's work read `place`.
    pub fn read(&self, card: u64, place: &Path) {
        self.note(card, place, false);
    }

    /// Notes that the card's work wrote `place`, and takes it off the reads.
    pub fn wrote(&self, card: u64, place: &Path) {
        self.note(card, place, true);
    }

    /// Forgets the card, as the source forgets the card's own place.
    pub fn forget(&self, card: u64) {
        self.cards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&card);
    }

    fn note(&self, card: u64, place: &Path, wrote: bool) {
        let mut cards = self.cards.lock().unwrap_or_else(PoisonError::into_inner);
        let places = cards.entry(card).or_default();
        let holds = |paths: &[PathBuf]| paths.iter().any(|there| there == place);
        if !wrote && holds(&places.wrote) {
            // A place the work wrote stays a write, however often it reads
            // that place afterwards.
            return;
        }
        let mine = if wrote {
            places.read.retain(|there| there != place);
            &mut places.wrote
        } else {
            &mut places.read
        };
        if !holds(mine) {
            mine.push(place.to_path_buf());
        }
    }
}
