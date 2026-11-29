// SPDX-License-Identifier: LicenseRef-Proprietary
//! Told when the person can act: the message the core sends the wrapper when
//! what wants the person changes, and the port that carries it (`NOTIFY-*` in
//! `specs/03-service.md`).
//!
//! The core says what changed and which rule says so. The wrapper decides
//! how: a desktop notification, a line in its own log, or a recording in a
//! test. A notice carries no body, no model text, and no key.

use std::time::{SystemTime, UNIX_EPOCH};

/// The most notices one wake may show. A sudden change of a large board is
/// one digest, not a stream.
pub const NOTICES_MOST: usize = 16;

/// The rule a [`Free`] carries when it is shown through [`Notify::show`].
/// It is not one of the `ATTN-*` rules: a free card asks for no action.
pub const FREE_RULE: &str = "free";

/// One entry that entered what wants the person: the card, the rule that put
/// it there, and the entry's version, as the time the entry was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The card.
    pub card: u64,
    /// The `ATTN-*` rule that put it in the set.
    pub rule: String,
    /// The version of the entry that put it there.
    pub at: SystemTime,
}

impl Notice {
    /// A notice that an entry entered the set.
    #[must_use]
    pub fn raised(card: u64, rule: &str, at: SystemTime) -> Notice {
        Notice {
            card,
            rule: rule.to_owned(),
            at,
        }
    }

    /// The same under the shorter name.
    #[must_use]
    pub fn new(card: u64, rule: &str, at: SystemTime) -> Notice {
        Notice::raised(card, rule, at)
    }

    /// The same under the verb a caller may use.
    #[must_use]
    pub fn raise(card: u64, rule: &str, at: SystemTime) -> Notice {
        Notice::raised(card, rule, at)
    }

    /// The notice a [`Free`] becomes on a port that shows notices alone.
    #[must_use]
    pub fn freed(card: u64) -> Notice {
        Notice {
            card,
            rule: FREE_RULE.to_owned(),
            at: UNIX_EPOCH,
        }
    }

    /// Whether this is a [`Free`] under the one-notice shape.
    #[must_use]
    pub fn is_free(&self) -> bool {
        self.rule == FREE_RULE
    }

    /// The card the notice is about.
    #[must_use]
    pub fn card(&self) -> u64 {
        self.card
    }

    /// The rule the notice names.
    #[must_use]
    pub fn rule(&self) -> &str {
        &self.rule
    }

    /// The entry's version.
    #[must_use]
    pub fn at(&self) -> SystemTime {
        self.at
    }
}

/// A card that left what wants the person, so work can go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Free {
    /// The card.
    pub card: u64,
}

impl From<Free> for Notice {
    fn from(free: Free) -> Notice {
        Notice::freed(free.card)
    }
}

/// The wrapper's notifications: its act, on its device. The core says *what*
/// and *why*; the adapter decides *how*.
pub trait Notify {
    /// Shows one notice. A notice names a card and a rule, and no text a
    /// person or a model wrote.
    fn show(&mut self, notice: &Notice);

    /// Shows that a card left the set, so work can go on. A wrapper that
    /// shows notices alone receives it as a free notice.
    fn show_free(&mut self, free: &Free) {
        self.show(&Notice::from(*free));
    }
}
