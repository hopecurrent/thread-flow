// SPDX-License-Identifier: LicenseRef-Proprietary
//! The real place of a test's folder, as a person's tools name it.
//!
//! A test makes its folders under the system's temporary folder, which on a
//! Mac is itself behind a link, so a test takes the real place before it
//! compares one with what the program says. The standard library's real
//! place of a folder on a lettered disk is written in the long form a
//! program may ask the system for (`\?\C:\...`), which `sh` and the
//! programs a script runs do not read; the same place in its plain form
//! (`C:\...`) is what they read, and what a person types. The form is read
//! from the path's own parts, so this holds the same on every system.

use std::io;
use std::path::{Component, Path, PathBuf, Prefix};

/// The real place of `path`: every link on the way to it followed, in the
/// plain form a person's tools read.
///
/// # Errors
///
/// When nothing is at `path`, or the device does not say.
pub fn real_place(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    let mut parts = real.components();
    let plain = match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(letter) => {
                let mut plain = PathBuf::from(format!("{}:", char::from(letter)));
                plain.push(Component::RootDir);
                plain.extend(parts.filter(|part| *part != Component::RootDir));
                plain
            }
            _ => real.clone(),
        },
        _ => real.clone(),
    };
    Ok(plain)
}
