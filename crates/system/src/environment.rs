// SPDX-License-Identifier: LicenseRef-Proprietary
//! What a program this one starts needs of the environment to run on this
//! system, and nothing more (`design/seams/system.md`, "What it offers";
//! `WEAVE-start-env`, `specs/11-weaves.md`). A caller that clears a child's
//! environment hands it these names, with the values this program has.

use std::ffi::OsString;

use crate::this;

/// The names a program started on this system needs, by this system's
/// spelling: on Unix `PATH`, `HOME`, `LANG`, and `TMPDIR`; on Windows
/// `PATH`, `PATHEXT`, `SystemRoot`, `ComSpec`, `TEMP`, `TMP`, and
/// `USERPROFILE`.
#[must_use]
pub fn kept_names() -> &'static [&'static str] {
    this::KEPT
}

/// Each of [`kept_names`] that `env` sets, with its value, in that order.
#[must_use]
pub fn kept_environment(env: &dyn Fn(&str) -> Option<OsString>) -> Vec<(&'static str, OsString)> {
    kept_names()
        .iter()
        .filter_map(|name| env(name).map(|value| (*name, value)))
        .collect()
}
