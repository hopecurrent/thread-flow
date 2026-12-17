// SPDX-License-Identifier: LicenseRef-Proprietary
//! A `PATH` taken apart, and a program found on it (`design/seams/system.md`,
//! "A program on the PATH"). The `PATH` is taken apart by the standard
//! library, by the system's own separator; which file names the system runs
//! for a program's name is the system's own.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::this;

/// Finds a program as a shell of this system would: `name` itself when it
/// holds a separator of folders, else the first folder of `path`, a `PATH`,
/// that holds it. A file counts when `is_file` says it is one, under any
/// name this system runs for `name`. Empty folders in `path` are passed
/// over.
#[must_use]
pub fn find_program(
    name: &str,
    path: impl AsRef<OsStr>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let names = this::program_names(name);
    if name.contains('/') || name.contains('\\') {
        return names
            .into_iter()
            .map(PathBuf::from)
            .find(|path| is_file(path));
    }
    std::env::split_paths(path.as_ref())
        .filter(|folder| !folder.as_os_str().is_empty())
        .flat_map(|folder| names.iter().map(move |name| folder.join(name)))
        .find(|path| is_file(path))
}
