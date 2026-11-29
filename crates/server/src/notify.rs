// SPDX-License-Identifier: LicenseRef-Proprietary
//! The hub's notifications: the wrapper's own log (`NOTIFY-log` in
//! `specs/03-service.md`). The core says what wants the person and which rule
//! says so; the log keeps one fixed event for it, and no text a person or a
//! model wrote.

use crate::log::CORE;
use crate::trace::wrote;
use thread_flow_ports::{Notice, Notify};

/// A wrapper that writes each notice to its own log.
#[derive(Clone, Copy, Debug, Default)]
pub struct LogNotify;

impl LogNotify {
    /// A log adapter.
    #[must_use]
    pub fn new() -> LogNotify {
        LogNotify
    }
}

impl Notify for LogNotify {
    fn show(&mut self, notice: &Notice) {
        if notice.is_free() {
            let card = notice.card;
            wrote!(info, target: CORE, event = "notice.free", card);
        } else {
            let (card, rule) = (notice.card, notice.rule.as_str());
            wrote!(info, target: CORE, event = "notice.shown", card, rule);
        }
    }
}
