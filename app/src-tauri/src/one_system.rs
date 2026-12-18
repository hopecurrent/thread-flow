// SPDX-License-Identifier: LicenseRef-Proprietary
//! What one system alone has: the only file of the shell that names a
//! system (decision 0025, point 1; `design/notes/2026-12-17-every-system.md`,
//! rule 1). The rest of the shell is one body for every system.
//!
//! Each thing here is offered under the name of what the shell needs, and
//! every system answers for it in a line of its own: it does it; it has no
//! need of it, since what it is for is already true there; or it lacks it
//! yet, and the answer says what that costs. None of these is a body that
//! does nothing in silence. The shell answers for five systems: macOS,
//! Linux and Windows, where it is the desktop app, and Android and iOS, a
//! phone or tablet, where it opens its window and no more yet
//! (`design/seams/screens.md`, "On a phone or tablet"). A system that is
//! none of the five does not compile, so one more system is a known amount
//! of work.
//!
//! Where the answer differs between a phone or tablet and a desktop, it is
//! written under Tauri's own `mobile` and `desktop` configurations, which
//! its build step sets; `target_os` is kept for what one system alone has.
//!
//! One more such thing lives where Rust puts it: `main.rs` asks Windows for
//! no console window in a release build, an attribute other systems ignore.
//!
//! Where [`ScriptSandbox`] lives is open under decision 0025, point 1: the
//! owner is deciding whether the script sandbox stays at all.

#[cfg(not(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows",
    target_os = "android",
    target_os = "ios"
)))]
compile_error!(
    "one_system.rs answers for macOS, Linux, Windows, Android and iOS; say there what this system does for each thing the shell needs"
);

/// Where a phone or tablet starts the shell (Tauri 2's layout for an app
/// that builds for phones).
#[allow(
    missing_docs,
    reason = "on iOS Tauri's mobile entry point writes `start_app`, the symbol the app's own `main` calls, public and with no doc of its own"
)]
pub mod phone {
    /// What a phone or tablet starts: Tauri's mobile entry point writes the
    /// symbol the app's own Android activity or iOS `main` calls, and that
    /// calls this. A desktop starts `main.rs` instead, which calls
    /// [`crate::run`] itself and ends with its status. A phone's system
    /// ends the app, not its status, so the status is not passed on; what
    /// went wrong was already said on standard error.
    #[cfg_attr(mobile, tauri::mobile_entry_point)]
    pub fn start() {
        let _status: std::process::ExitCode = crate::run();
    }
}

/// Whether the core runs on this device, in the shell's own process. The
/// core is what starts `stol` and card scripts and finds a local model on
/// this device's loopback address; where it does not run here, none of
/// those does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Core {
    /// The shell starts the core in its own process, and the window shows
    /// the screens over it.
    InTheShell,
    /// Not on this device: a phone or tablet does not run the core, its
    /// store, its weaves, its scripts or a model. The window shows the
    /// shell's own page with [`Core::NOT_HERE`] in place of the screens.
    NotOnThisDevice,
}

impl Core {
    /// What the window says where the core does not run on this device.
    pub const NOT_HERE: &'static str = "Thread Flow's work does not run on a phone or tablet yet. \
         Nothing on this device can change that, so opening it again shows this page again.";
}

/// A desktop runs the core in the shell's process.
#[cfg(desktop)]
pub const CORE: Core = Core::InTheShell;

/// A phone or tablet does not run the core.
#[cfg(mobile)]
pub const CORE: Core = Core::NotOnThisDevice;

/// What became of the person's own `PATH`, which the core needs to find the
/// programs the person installed (the Node it runs scripts with).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonsPath {
    /// This system starts every app with the account's own `PATH`, the one
    /// the person set: there is nothing to take.
    NotNeeded,
    /// Not taken: the program goes on with the `PATH` it was started with.
    /// From a terminal that is the person's; from a desktop launcher it is
    /// the session's, which may lack the folders the person's shell start-up
    /// files add, and a program installed there is then not found.
    NotTaken,
    /// It was asked for, and this process goes on with the `PATH` it has:
    /// that was the person's already, the login shell said no other, or the
    /// start again failed and said why on standard error.
    Kept,
    /// There is none to take: a phone or tablet has no login shell and no
    /// programs the person installed for the app to start, and the shell
    /// starts none there ([`Core::NotOnThisDevice`]).
    NoneOnThisDevice,
}

/// Takes the person's own `PATH` before anything else starts.
///
/// A Mac gives an app opened from Finder or the Dock launchd's bare `PATH`
/// (`login`): there this program starts itself again, in this process, with
/// the login shell's, and comes back only when there is nothing to change or
/// the start failed. Windows starts every app with the account's `PATH`.
/// Linux has no one bare `PATH` that tells a launcher's start from a
/// terminal's, so `login`'s test does not apply there, and the `PATH` is not
/// taken. A phone or tablet has no `PATH` of the person's.
#[must_use]
pub fn take_the_persons_path() -> PersonsPath {
    #[cfg(target_os = "macos")]
    {
        mac::start_again_with_the_login_path();
        PersonsPath::Kept
    }
    #[cfg(target_os = "linux")]
    {
        PersonsPath::NotTaken
    }
    #[cfg(target_os = "windows")]
    {
        PersonsPath::NotNeeded
    }
    #[cfg(mobile)]
    {
        PersonsPath::NoneOnThisDevice
    }
}

/// The name the device shows the shell's notices under, as Tauri's
/// notification plugin chooses it (`tauri-plugin-notification` 2.4: its
/// `src/desktop.rs`, and on a phone its `android/` and `ios/` sides), so
/// the shell can say at start where they go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticesShownAs {
    /// Another program's, which the device already knows: on Windows
    /// "Windows PowerShell" for a build run from `target\debug` or
    /// `target\release`; on a Mac "Terminal" for a build without the
    /// `custom-protocol` feature.
    Borrowed(&'static str),
    /// The app's identifier, `app.thread-flow.shell` (`tauri.conf.json`),
    /// which the device shows notices under only once it knows an app with
    /// it. Windows knows it once the installer put it on the Start menu's
    /// shortcut (`tauri.windows.conf.json`), and drops the notices of a copy
    /// that was not installed without a word. A Mac knows it once
    /// `thread-flow.app` was built or opened; before that the plugin names
    /// no app, which was not seen on this desk.
    IdentifierIfRegistered,
    /// The program file's own name, which the desktop's notification
    /// service shows as it is.
    ProgramName,
    /// The app itself, with its own name, once the person allowed its
    /// notices. The plugin's phone side posts each notice as this app: on
    /// Android in a channel of the app's own, with the app's small icon or
    /// else Android's own; on iOS through the app's notification centre,
    /// shown even while the app is open. Android from version 13 and iOS
    /// show an app's notices only once the person allowed them, and the
    /// shell never asks, so until the person allows them in the device's
    /// settings each is dropped without a word.
    TheAppIfAllowed,
    /// None: the plugin cannot name the program's file, and refuses each
    /// notice before it sends it.
    Refused,
}

impl NoticesShownAs {
    /// Whether the device may drop the notices without a word.
    #[must_use]
    pub const fn may_be_dropped(self) -> bool {
        matches!(
            self,
            NoticesShownAs::IdentifierIfRegistered
                | NoticesShownAs::TheAppIfAllowed
                | NoticesShownAs::Refused
        )
    }
}

/// The name this build's notices are shown under, by the plugin's own test.
#[must_use]
pub fn notices_shown_as() -> NoticesShownAs {
    #[cfg(target_os = "windows")]
    {
        let Some(folder) = tauri::utils::platform::current_exe()
            .ok()
            .and_then(|program| program.parent().map(std::path::Path::to_path_buf))
        else {
            return NoticesShownAs::Refused;
        };
        let target = std::path::Path::new("target");
        if folder.ends_with(target.join("debug")) || folder.ends_with(target.join("release")) {
            NoticesShownAs::Borrowed("Windows PowerShell")
        } else {
            NoticesShownAs::IdentifierIfRegistered
        }
    }
    #[cfg(target_os = "macos")]
    {
        if tauri::is_dev() {
            NoticesShownAs::Borrowed("Terminal")
        } else {
            NoticesShownAs::IdentifierIfRegistered
        }
    }
    #[cfg(target_os = "linux")]
    {
        NoticesShownAs::ProgramName
    }
    #[cfg(mobile)]
    {
        NoticesShownAs::TheAppIfAllowed
    }
}

/// Where card scripts run when the shell is a developer's build (`locate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptSandbox {
    /// In the sandbox runtime the source tree installs, which wraps this
    /// system's own sandbox and needs nothing set up beforehand.
    Runtime,
    /// Nowhere yet: the runtime needs a setup of the whole device here, which
    /// is step 9 of `design/notes/2026-12-17-every-system.md`. The core is
    /// named no sandbox and refuses scripts; the shell logs why at start.
    NotSetUp,
    /// Nowhere: a phone or tablet runs no card script on the device. It has
    /// no program to run one with and no sandbox for it, and the core that
    /// would run it is not on the device either ([`Core::NotOnThisDevice`]).
    NotOnThisDevice,
}

/// A Mac's sandbox is `sandbox-exec`, which the runtime drives as it is.
#[cfg(target_os = "macos")]
pub const SCRIPT_SANDBOX: ScriptSandbox = ScriptSandbox::Runtime;

/// Linux's sandbox is bubblewrap, which the runtime drives as it is.
#[cfg(target_os = "linux")]
pub const SCRIPT_SANDBOX: ScriptSandbox = ScriptSandbox::Runtime;

/// Windows' runtime runs a script as an account of its own behind a filter
/// of the whole device, both made by a setup the source tree does not do.
#[cfg(target_os = "windows")]
pub const SCRIPT_SANDBOX: ScriptSandbox = ScriptSandbox::NotSetUp;

/// A phone or tablet runs no script on the device.
#[cfg(mobile)]
pub const SCRIPT_SANDBOX: ScriptSandbox = ScriptSandbox::NotOnThisDevice;

/// What a Mac alone needs.
#[cfg(target_os = "macos")]
mod mac {
    use crate::login;
    use std::path::Path;
    use std::time::Duration;

    /// How long the person's login shell may take to say its `PATH`.
    const LOGIN_LIMIT: Duration = Duration::from_secs(10);

    /// Starts this program again, in this process, with the `PATH` of the
    /// person's login shell when a Mac started it with none of its own
    /// (`login`). Comes back when there is nothing to change, or when the
    /// start failed, which it says on standard error.
    pub(super) fn start_again_with_the_login_path() {
        let path = login::path_for(
            std::env::var("PATH").ok().as_deref(),
            std::env::var_os("SHELL").as_deref().map(Path::new),
            LOGIN_LIMIT,
        );
        let (Some(path), Ok(program)) = (path, std::env::current_exe()) else {
            return;
        };
        let failed = std::os::unix::process::CommandExt::exec(
            std::process::Command::new(program)
                .args(std::env::args_os().skip(1))
                .env("PATH", path),
        );
        eprintln!(
            "thread-flow: the app could not start again with the login shell's PATH: {failed}"
        );
    }
}
