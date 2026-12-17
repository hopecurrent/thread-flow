// SPDX-License-Identifier: LicenseRef-Proprietary
//! Where this system keeps a person's data of apps (`design/seams/system.md`,
//! "Where apps keep a person's data"). Which variable names it, and the
//! folder under it, are the system's own.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::this;

/// The folder this system keeps a person's data of apps in, each app in a
/// folder of its own below it, read from the environment `env`: on Windows
/// `%APPDATA%`; on a Mac `~/Library/Application Support`; on any other Unix
/// `$XDG_DATA_HOME`, or `~/.local/share` when that is not set. A variable
/// that is empty counts as not set.
///
/// # Errors
///
/// The name of the variable that must name it and is not set: `APPDATA` on
/// Windows, `HOME` elsewhere.
pub fn app_data_folder(env: &dyn Fn(&str) -> Option<OsString>) -> Result<PathBuf, &'static str> {
    let set = |name: &str| {
        env(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    this::app_data_folder(&set)
}
