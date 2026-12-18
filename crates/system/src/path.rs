// SPDX-License-Identifier: LicenseRef-Proprietary
//! A `PATH` taken apart, a program found on it, and the name of a program's
//! file (`design/seams/system.md`, "A program on the PATH"). The `PATH` is
//! taken apart by the standard library, by the system's own separator; which
//! file names the system runs for a program's name is the system's own.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::this;

/// Finds a program as a shell of this system would: `name` itself when it
/// holds a separator of folders, else the first folder of `path`, a `PATH`,
/// that holds it. A file counts when `is_file` says it is one, under any
/// name this system starts as a program for `name`. Empty folders in `path`
/// are passed over.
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

/// Whether a file's name on this system can hold `mark`: every mark but the
/// separator of folders and the zero on Unix; on Windows none of the marks
/// it keeps out of names (`<`, `>`, `:`, `"`, `/`, `\`, `|`, `?`, `*`) and
/// no control character. A file format that needs a mark in its names, as
/// a Maildir needs `:`, asks this before it keeps or reads such a name
/// (`design/seams/system.md`, "A file's name").
#[must_use]
pub fn name_holds(mark: char) -> bool {
    this::name_holds(mark)
}

/// The name of the file of the program `name` on this system: `name` on
/// Unix, `name.exe` on Windows. A file kept under this name is one this
/// system starts as a program by its whole path.
#[must_use]
pub fn program_file_name(name: &str) -> OsString {
    this::program_file_name(name)
}
