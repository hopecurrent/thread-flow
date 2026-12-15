// SPDX-License-Identifier: LicenseRef-Proprietary
//! The outside's facts: the keys the core applied once, the cursor each
//! folder's poller reached, and the last fact each card saw (`OUT-*` in
//! `specs/03-service.md`).
//!
//! The ledger lives in the store's settings, beside the person's settings.
//! It is not an entry: a fact the outside reports is not a change to a task
//! until the core applies it, and a duplicate changes nothing.

use std::collections::{BTreeMap, BTreeSet};

use thread_flow_ports::Store;
use thread_flow_ports::folder::{Cursor, OutsideEvent, OutsideKind};
use thread_flow_protocol::OutsideView;

use crate::cards::Board;
use thread_flow_domain::graph::TaskId;

/// The setting the outside ledger lives under.
pub const SETTING: &str = "outside-events";

/// The most applied keys the ledger keeps. A key older than this can be
/// applied once more after a restart; a folder's cursor is what keeps a
/// poller from rereading that far, and this is the bound that keeps the
/// setting small.
pub const KEYS_MOST: usize = 8_192;

/// The most folders whose cursor the ledger keeps.
pub const FOLDERS_MOST: usize = 256;

/// What the core remembers about the outside.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ledger {
    /// The keys already applied, oldest first.
    applied: Vec<String>,
    /// The last fact each card saw.
    cards: BTreeMap<u64, OutsideView>,
    /// The cursor the next observation of each folder starts at.
    #[serde(deserialize_with = "cursors")]
    cursors: BTreeMap<String, Cursor>,
}

/// Reads each folder's cursor. An earlier release kept a count of commits,
/// which says nothing about a branch: its folder has no cursor, and starts
/// at its branches' commits of now (`OUT-cursor`).
fn cursors<'de, D>(deserializer: D) -> Result<BTreeMap<String, Cursor>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let kept: BTreeMap<String, serde_json::Value> = serde::Deserialize::deserialize(deserializer)?;
    Ok(kept
        .into_iter()
        .filter_map(|(folder, cursor)| Some((folder, serde_json::from_value(cursor).ok()?)))
        .collect())
}

impl Ledger {
    /// The ledger a store keeps, or an empty one when it keeps none.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or the setting it holds is not a
    /// ledger.
    pub fn load(store: &dyn Store) -> std::io::Result<Ledger> {
        match store.setting(SETTING)? {
            None => Ok(Ledger::default()),
            Some(bytes) => serde_json::from_slice(&bytes).map_err(|err| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("the outside ledger: {err}"),
                )
            }),
        }
    }

    /// Keeps this ledger in the store.
    ///
    /// # Errors
    ///
    /// When the store refuses the setting.
    pub fn keep(&self, store: &mut dyn Store) -> std::io::Result<()> {
        let text = serde_json::to_vec(self)
            .map_err(|err| std::io::Error::other(format!("the outside ledger: {err}")))?;
        store.keep_setting(SETTING, &text)
    }

    /// Whether `key` was applied already.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.applied.iter().any(|kept| kept == key)
    }

    /// Keeps `key` as applied and records the last fact `card` saw, applied or
    /// ignored.
    pub fn record(&mut self, key: String, card: TaskId, view: OutsideView) {
        if !self.has(&key) {
            if self.applied.len() == KEYS_MOST {
                self.applied.remove(0);
            }
            self.applied.push(key);
        }
        self.cards.insert(card.number(), view);
    }

    /// The last fact a card saw.
    #[must_use]
    pub fn last(&self, card: u64) -> Option<OutsideView> {
        self.cards.get(&card).cloned()
    }

    /// The cursor a folder's next observation starts at, or none for a
    /// folder never observed.
    #[must_use]
    pub fn cursor(&self, folder: &str) -> Option<&Cursor> {
        self.cursors.get(folder)
    }

    /// Keeps the cursor a folder's last observation ended at.
    pub fn advance(&mut self, folder: &str, next: Cursor) {
        if self.cursors.len() < FOLDERS_MOST || self.cursors.contains_key(folder) {
            self.cursors.insert(folder.to_owned(), next);
        }
    }
}

/// The key the applied set holds for `event`.
#[must_use]
pub fn key(event: &OutsideEvent) -> String {
    event.key()
}

/// The event as the card's view shows it.
#[must_use]
pub fn view(event: &OutsideEvent, applied: bool, reason: Option<String>) -> OutsideView {
    let (log_tail, who) = match &event.kind {
        OutsideKind::GateFailed { log_tail, .. } => (Some(log_tail.clone()), None),
        OutsideKind::ReviewAsked { who, .. } | OutsideKind::ReviewApproved { who, .. } => {
            (None, Some(who.clone()))
        }
        _ => (None, None),
    };
    let reason = reason.or_else(|| match &event.kind {
        OutsideKind::Closed { why, .. } => Some(why.clone()),
        _ => None,
    });
    OutsideView {
        id: event.external_id.clone(),
        external_id: event.external_id.clone(),
        folder: event.folder.clone(),
        kind: event.kind.word().to_owned(),
        sha: event.sha().to_owned(),
        applied,
        reason,
        log_tail,
        who,
    }
}

/// The task's routine, when the card names one.
#[must_use]
pub fn routine(board: &Board, id: TaskId) -> Option<String> {
    board
        .graph
        .task(id)
        .and_then(|task| task.practice())
        .map(|practice| practice.routine.clone())
}

/// Whether the card's routine has a review after its gate. The wake table
/// is the routine's (`OUT-wake`): a gate's pass wakes the reviewer a
/// `review` routine names, and otherwise runs the doer on.
#[must_use]
pub fn reviewed(board: &Board, id: TaskId) -> bool {
    routine(board, id).is_some_and(|routine| routine == "review" || routine.contains("review"))
}

/// The reviewer a gate's pass waits on. The review routine's own card names
/// the person who reviews; without one, the person is the reviewer.
#[must_use]
pub fn reviewer(board: &Board, id: TaskId) -> String {
    board
        .graph
        .task(id)
        .map(|task| match task.doer() {
            thread_flow_domain::task::Doer::Person => String::from("the person"),
            thread_flow_domain::task::Doer::Character { model } => model.clone(),
            thread_flow_domain::task::Doer::Nobody => String::from("reviewer"),
        })
        .unwrap_or_else(|| String::from("reviewer"))
}

/// The applied keys, for a reader outside the core.
#[must_use]
pub fn keys(ledger: &Ledger) -> BTreeSet<String> {
    ledger.applied.iter().cloned().collect()
}
