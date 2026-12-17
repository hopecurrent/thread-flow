// SPDX-License-Identifier: LicenseRef-Proprietary
//! What one system alone has: the only file of the shell that names a
//! system (decision 0025, point 1; `design/notes/2026-12-17-every-system.md`,
//! rule 1). The rest of the shell is one body for every system.
//!
//! Each thing here is offered under the name of what the shell needs, and
//! every system answers for it in a line of its own: it does it; it has no
//! need of it, since what it is for is already true there; or it lacks it
//! yet, and the answer says what that costs. None of these is a body that
//! does nothing in silence. A system this file does not answer for does not
//! compile, so one more system is a known amount of work.
//!
//! One more such thing lives where Rust puts it: `main.rs` asks Windows for
//! no console window in a release build, an attribute other systems ignore.

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
compile_error!(
    "one_system.rs answers for macOS, Linux and Windows; say there what this system does for each thing the shell needs"
);

/// What became of the person's own `PATH`, which the core needs to find the
/// programs the person installed (the Node it runs scripts with).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonsPath {
    /// This system starts an app with the person's `PATH`: there is nothing
    /// to take.
    NotNeeded,
    /// It was asked for, and this process goes on with the `PATH` it has:
    /// that was the person's already, the login shell said no other, or the
    /// start again failed and said why on standard error.
    Kept,
}

/// Takes the person's own `PATH` before anything else starts.
///
/// A Mac gives an app opened from Finder or the Dock launchd's bare `PATH`
/// (`login`): there this program starts itself again, in this process, with
/// the login shell's, and comes back only when there is nothing to change or
/// the start failed. Linux and Windows start an app with the person's `PATH`.
#[must_use]
pub fn take_the_persons_path() -> PersonsPath {
    #[cfg(target_os = "macos")]
    {
        mac::start_again_with_the_login_path();
        PersonsPath::Kept
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        PersonsPath::NotNeeded
    }
}

/// Where card scripts run when the shell is a developer's build (`locate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptSandbox {
    /// In the sandbox runtime the source tree installs, which wraps this
    /// system's own sandbox and needs nothing set up beforehand.
    Runtime,
    /// Nowhere yet: the runtime needs a setup of the whole device here, which
    /// is step 9 of the plan. The core is named no sandbox and refuses scripts.
    NotSetUp,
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
