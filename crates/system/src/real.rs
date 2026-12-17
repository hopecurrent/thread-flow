// SPDX-License-Identifier: LicenseRef-Proprietary
//! A path made real, in the form this system's programs read
//! (`design/seams/system.md`, "A path made real"). The path is resolved by
//! the standard library on every system; which form of it the programs this
//! one starts can read is the system's own.

use std::io;
use std::path::{Path, PathBuf};

use crate::this;

/// The real place of `path`: absolute, every `.` and `..` taken, and every
/// link on the way followed, in the form the programs this one hands it to
/// read, such as `git`, `sh` and `node`, and a person types. On Unix that is
/// the one form a path has. On Windows it is the ordinary form (`C:\…`,
/// `\\server\share\…`) whenever the path can be written in it, and the long
/// form (`\\?\C:\…`) only when it cannot: a path of 260 characters or more,
/// or one with a name the ordinary form reads as another, such as `CON` or a
/// name that ends in a dot.
///
/// Every path the workspace makes real goes through here, so the form of a
/// path is settled once.
///
/// # Errors
///
/// When nothing is at `path`, or a part of it above the end is no folder, or
/// the system does not say.
pub fn real_path(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    Ok(this::readable(real))
}
