// SPDX-License-Identifier: LicenseRef-Proprietary
//! The shell's notifications: one on the person's own device, grouped by
//! card (`NOTIFY-port` in `specs/03-service.md`). The core says what wants
//! the person and which rule says so; the shell decides how the device shows
//! it. A recording form keeps what it would show, so the adapter's contract
//! is a test without a desktop.
//!
//! The device is reached through Tauri's notification plugin, which does it
//! on every system the shell runs on: a Mac's notification centre, Windows'
//! toasts, the desktop notification service of Linux over D-Bus, and the
//! app's own notices on Android and iOS (decision 0025, point 5). The plugin lives in the window's app, which
//! starts after the core, so the adapter holds what comes before it.
//!
//! What the device does with a notice is not known here: on a desktop the
//! plugin hands it to the system in a task of its own and drops the answer
//! (`tauri-plugin-notification` 2.4, `src/desktop.rs`), and on a phone the
//! system shows it only if the person allowed the app's notices. The name the
//! device shows it under, and whether it may drop it, is said once at start
//! (`one_system::notices_shown_as`; `design/seams/notify.md`).

use std::sync::{Arc, Mutex, PoisonError};
use tauri::plugin::{Plugin, TauriPlugin};
use tauri::{AppHandle, Runtime};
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

/// Tauri's notification plugin as the shell uses it: the device side alone.
///
/// The plugin as it comes puts a script in every page, which replaces the
/// page's `window.Notification` and, on a Mac and on Linux, asks the plugin
/// on each load whether notices are allowed, a call the window's capability
/// refuses. The screens raise no notice; the core does, through
/// [`ShellNotify`]. So this form leaves out the script and the commands a
/// page would call, and keeps the rest: the plugin's setup, which the
/// adapter's [`NotificationExt`] needs, and its hooks.
#[must_use]
pub fn plugin<R: Runtime>() -> DeviceOnly<R> {
    DeviceOnly(tauri_plugin_notification::init())
}

/// The notification plugin without its page script or its commands
/// ([`plugin`]).
pub struct DeviceOnly<R: Runtime>(TauriPlugin<R>);

impl<R: Runtime> Plugin<R> for DeviceOnly<R> {
    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn initialize(
        &mut self,
        app: &AppHandle<R>,
        config: serde_json::Value,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.0.initialize(app, config)
    }

    fn window_created(&mut self, window: tauri::Window<R>) {
        self.0.window_created(window);
    }

    fn webview_created(&mut self, webview: tauri::Webview<R>) {
        self.0.webview_created(webview);
    }

    fn on_navigation(&mut self, webview: &tauri::Webview<R>, url: &tauri::Url) -> bool {
        self.0.on_navigation(webview, url)
    }

    fn on_page_load(
        &mut self,
        webview: &tauri::Webview<R>,
        payload: &tauri::webview::PageLoadPayload<'_>,
    ) {
        self.0.on_page_load(webview, payload);
    }

    fn on_event(&mut self, app: &AppHandle<R>, event: &tauri::RunEvent) {
        self.0.on_event(app, event);
    }
}

/// Where the adapter's notices go.
enum Device {
    /// Into a record: a test's adapter.
    Recording(Vec<Notice>),
    /// The app is not up yet; these wait for it, in order.
    Waiting(Vec<Notice>),
    /// The app, whose notification plugin hands them to the device.
    Up(AppHandle),
}

/// The shell's adapter. Live, it has the device show each notice and keeps
/// none once the app is up; recording, it keeps each and shows none.
#[derive(Clone)]
pub struct ShellNotify {
    device: Arc<Mutex<Device>>,
}

impl std::fmt::Debug for ShellNotify {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let device = match &*self.lock() {
            Device::Recording(kept) => format!("recording {}", kept.len()),
            Device::Waiting(waiting) => format!("{} waiting for the app", waiting.len()),
            Device::Up(_) => String::from("the app"),
        };
        out.debug_struct("ShellNotify")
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
            device: Arc::new(Mutex::new(device)),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Device> {
        self.device.lock().unwrap_or_else(PoisonError::into_inner)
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
        ShellNotify::with(Device::Recording(Vec::new()))
    }

    /// Hands the adapter the app whose notification plugin shows on the
    /// device, and shows what waited for it. A recording adapter stays one.
    pub fn attach(&self, app: &AppHandle) {
        let mut device = self.lock();
        let Device::Waiting(waited) = &mut *device else {
            return;
        };
        for notice in std::mem::take(waited) {
            show_on(app, &notice);
        }
        *device = Device::Up(app.clone());
    }

    /// Every notice a recording adapter was given, in order; nothing for a
    /// live one, which keeps none.
    #[must_use]
    pub fn notices(&self) -> Vec<Notice> {
        match &*self.lock() {
            Device::Recording(kept) => kept.clone(),
            Device::Waiting(_) | Device::Up(_) => Vec::new(),
        }
    }

    /// Forgets what a recording adapter recorded.
    pub fn clear(&self) {
        if let Device::Recording(kept) = &mut *self.lock() {
            kept.clear();
        }
    }
}

/// Hands `notice` to the device through the plugin. The title is the
/// card's, so the device groups a card's notices together; the body is the
/// rule id. What the device then does is not known here (the module's
/// doc). The plugin refuses a notice before it sends it only when it cannot
/// name the program's file, which it needs on Windows; that refusal is
/// logged, and the core goes on.
fn show_on(app: &AppHandle, notice: &Notice) {
    let handed = app
        .notification()
        .builder()
        .title(title(notice.card))
        .body(line(notice))
        .show();
    if let Err(err) = handed {
        tracing::warn!(
            event = "notice.refused",
            file = file!(),
            line = line!(),
            card = notice.card,
            error = %err,
        );
    }
}

impl Notify for ShellNotify {
    fn show(&mut self, notice: &Notice) {
        match &mut *self.lock() {
            Device::Recording(kept) => kept.push(notice.clone()),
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
