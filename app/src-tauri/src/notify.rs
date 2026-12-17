// SPDX-License-Identifier: LicenseRef-Proprietary
//! The shell's notifications: one on the person's own device, grouped by
//! card (`NOTIFY-port` in `specs/03-service.md`). The core says what wants
//! the person and which rule says so; the shell decides how the device shows
//! it. A recorder keeps what it would show, so the adapter's contract is a
//! test without a desktop.
//!
//! The device is reached through Tauri's notification plugin, which does it
//! on every system the shell runs on: a Mac's notification centre, Windows'
//! toasts, and the desktop notification service of Linux over D-Bus
//! (decision 0025, point 5). The plugin lives in the window's app, which
//! starts after the core, so the adapter holds what comes before it.

use std::sync::{Arc, Mutex, PoisonError};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;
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

/// Where the adapter's notices go besides its record.
enum Device {
    /// Nowhere: a test's adapter only records.
    None,
    /// The app is not up yet; these wait for it, in order.
    Waiting(Vec<Notice>),
    /// The app, whose notification plugin shows them.
    Up(AppHandle),
}

/// What the adapter keeps.
struct Kept {
    shown: Vec<Notice>,
    device: Device,
}

/// The shell's adapter. It keeps every notice and, when live, has the
/// device show it.
#[derive(Clone)]
pub struct ShellNotify {
    kept: Arc<Mutex<Kept>>,
}

impl std::fmt::Debug for ShellNotify {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kept = self.lock();
        let device = match &kept.device {
            Device::None => "none",
            Device::Waiting(_) => "waiting for the app",
            Device::Up(_) => "the app",
        };
        out.debug_struct("ShellNotify")
            .field("shown", &kept.shown)
            .field("device", &device)
            .finish()
    }
}

impl Default for ShellNotify {
    fn default() -> ShellNotify {
        ShellNotify::new()
    }
}

impl ShellNotify {
    fn with(device: Device) -> ShellNotify {
        ShellNotify {
            kept: Arc::new(Mutex::new(Kept {
                shown: Vec::new(),
                device,
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// An adapter that shows on the device once the app is up
    /// ([`ShellNotify::attach`]), and holds what comes before.
    #[must_use]
    pub fn new() -> ShellNotify {
        ShellNotify::with(Device::Waiting(Vec::new()))
    }

    /// An adapter that only records, as a test of the adapter uses.
    #[must_use]
    pub fn recording() -> ShellNotify {
        ShellNotify::with(Device::None)
    }

    /// Hands the adapter the app whose notification plugin shows on the
    /// device, and shows what waited for it. A recording adapter stays one.
    pub fn attach(&self, app: &AppHandle) {
        let mut kept = self.lock();
        let Device::Waiting(waited) = &mut kept.device else {
            return;
        };
        let waited = std::mem::take(waited);
        for notice in &waited {
            show_on(app, notice);
        }
        kept.device = Device::Up(app.clone());
    }

    /// Every notice this adapter was given, in order.
    #[must_use]
    pub fn notices(&self) -> Vec<Notice> {
        self.lock().shown.clone()
    }

    /// Forgets what was recorded.
    pub fn clear(&self) {
        self.lock().shown.clear();
    }
}

/// Has the device show `notice`. The title is the card's, so the device
/// groups a card's notices together; the body is the rule id. A device that
/// refuses is logged, and the core goes on.
fn show_on(app: &AppHandle, notice: &Notice) {
    let shown = app
        .notification()
        .builder()
        .title(title(notice.card))
        .body(line(notice))
        .show();
    if let Err(err) = shown {
        tracing::warn!(
            event = "notice.unshown",
            file = file!(),
            line = line!(),
            card = notice.card,
            error = %err,
        );
    }
}

impl Notify for ShellNotify {
    fn show(&mut self, notice: &Notice) {
        let mut kept = self.lock();
        kept.shown.push(notice.clone());
        match &mut kept.device {
            Device::None => {}
            Device::Waiting(waiting) => waiting.push(notice.clone()),
            Device::Up(app) => show_on(app, notice),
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
