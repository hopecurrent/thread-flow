// SPDX-License-Identifier: LicenseRef-Proprietary
//! The shell's notifications: one on the person's own device, grouped by
//! card (`NOTIFY-device` in `specs/03-service.md`). The core says what wants
//! the person and which rule says so; the shell decides how the device shows
//! it. A recorder keeps what it would show, so the adapter's contract is a
//! test without a desktop.

use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_ports::{Notice, Notify};

/// The title a card's notifications share, so a device groups them.
#[must_use]
pub fn title(card: u64) -> String {
    format!("Thread Flow · card {card}")
}

/// The one line a device shows: the rule, and never a card's body or a
/// model's words.
#[must_use]
pub fn line(notice: &Notice) -> String {
    if notice.is_free() {
        String::from("work can go on")
    } else {
        notice.rule.clone()
    }
}

/// The shell's adapter. It keeps every notice and, when live, asks the
/// device's own notification program to show it.
#[derive(Clone, Debug)]
pub struct ShellNotify {
    live: bool,
    shown: Arc<Mutex<Vec<Notice>>>,
}

impl Default for ShellNotify {
    fn default() -> ShellNotify {
        ShellNotify::new()
    }
}

impl ShellNotify {
    /// An adapter that shows on the device.
    #[must_use]
    pub fn new() -> ShellNotify {
        ShellNotify {
            live: true,
            shown: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// An adapter that only records, as a test of the adapter uses.
    #[must_use]
    pub fn recording() -> ShellNotify {
        ShellNotify {
            live: false,
            shown: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Every notice this adapter was given, in order.
    #[must_use]
    pub fn notices(&self) -> Vec<Notice> {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Forgets what was recorded.
    pub fn clear(&self) {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Asks the device's notification program, if it has one. The title is
    /// the card's, so the device groups a card's notices together; the body
    /// is the rule id.
    fn show_on_device(&self, notice: &Notice) {
        let title = title(notice.card);
        let body = line(notice);
        #[cfg(target_os = "macos")]
        {
            // The words go as arguments, never as a script, so nothing in a
            // notice can become AppleScript.
            let script = "on run argv\n\
                display notification (item 2 of argv) with title (item 1 of argv)\n\
                end run";
            drop(
                Command::new("osascript")
                    .arg("-e")
                    .arg(script)
                    .arg(&title)
                    .arg(&body)
                    .spawn(),
            );
        }
        #[cfg(target_os = "linux")]
        {
            drop(Command::new("notify-send").arg(&title).arg(&body).spawn());
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = (&title, &body);
        }
    }
}

impl Notify for ShellNotify {
    fn show(&mut self, notice: &Notice) {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(notice.clone());
        if self.live {
            self.show_on_device(notice);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ShellNotify, line, title};
    use std::time::UNIX_EPOCH;
    use thread_flow_ports::{Notice, Notify};

    #[test]
    fn notify_device_a_notice_names_its_card_and_rule_and_no_card_text() {
        let mut notify = ShellNotify::recording();
        notify.show(&Notice::raised(7, "ATTN-answer", UNIX_EPOCH));
        assert_eq!(notify.notices().len(), 1);
        assert_eq!(title(7), "Thread Flow · card 7");
        assert_eq!(line(&notify.notices()[0]), "ATTN-answer");
    }

    #[test]
    fn notify_device_a_card_groups_under_one_title_and_a_free_is_not_a_rule() {
        let mut notify = ShellNotify::recording();
        notify.show(&Notice::raised(7, "ATTN-answer", UNIX_EPOCH));
        notify.show(&Notice::freed(7));
        let shown = notify.notices();
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|notice| title(notice.card) == title(7)));
        assert_eq!(line(&shown[1]), "work can go on");
    }
}
