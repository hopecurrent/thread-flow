// SPDX-License-Identifier: LicenseRef-Proprietary
//! A file only this account reads: made so, and whether one is
//! (`design/seams/system.md`, "A file only this account reads"). Those who
//! may read every file on a device, as its administrators may, are not
//! counted: no system keeps a file from them.

use std::fs::File;
use std::io;
use std::path::Path;

use crate::this;

/// Makes the new file `path`, open to this account alone, and opens it to
/// be written. A file already there is never taken over.
///
/// # Errors
///
/// When a file is already at `path`, its folder is not there, or the device
/// refuses.
pub fn make_private_file(path: &Path) -> io::Result<File> {
    this::make_private_file(path)
}

/// Makes the folder `path`, with any folder above it that is missing, and
/// leaves it open to this account alone: what is made in it later is closed
/// to others as well.
///
/// # Errors
///
/// When the device refuses, or the folder is there and cannot be closed to
/// the other accounts.
pub fn make_private_folder(path: &Path) -> io::Result<()> {
    this::make_private_folder(path)
}

/// Whether the file `path` is open to this account alone: no other account
/// may read it, write it, or run it.
///
/// # Errors
///
/// When the file is not there or the device does not say.
pub fn is_private(path: &Path) -> io::Result<bool> {
    this::is_private(path)
}

/// What a person types on this system to make the file `path` open to their
/// account alone, for words that ask them to.
#[must_use]
pub fn how_to_make_private(path: &Path) -> String {
    this::how_to_make_private(path)
}
