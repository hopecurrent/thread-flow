// SPDX-License-Identifier: LicenseRef-Proprietary
//! A file only this account reads: made so, opened only when it is so, and
//! whether one is (`design/seams/system.md`, "A file only this account
//! reads"). Those who may read every file on a device, as its administrators
//! may, are not counted: no system keeps a file from them.

use std::fmt;
use std::fs::File;
use std::io;
use std::path::Path;

use crate::this;

/// Why a file or a folder is not open to this account alone, as a value a
/// caller tells apart without reading words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cause {
    /// Other accounts may open it, by what it says itself: on Unix the
    /// group's or others' bits of its mode; on Windows entries for others
    /// in its access list, or no access list at all.
    OpenToOthers,
    /// Other accounts may open it by entries its access list takes from the
    /// folder above (Windows).
    TakenFromAbove,
    /// Another account owns it, and an owner may let others in (Windows).
    AnotherOwner,
    /// It is not a plain file or folder.
    NotPlain,
    /// It is itself a link or a junction, so what it leads to is not what
    /// was checked (Windows).
    Link,
}

/// Why a file or a folder is not open to this account alone: the cause as a
/// value, in words for a person, with the line they type to make it so when
/// a line can.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotPrivate {
    cause: Cause,
    reason: String,
    fix: Option<String>,
}

impl NotPrivate {
    /// One that other accounts may open by what it says itself
    /// ([`Cause::OpenToOthers`]), with its reason and, when a line makes it
    /// private, that line.
    #[cfg_attr(
        windows,
        expect(dead_code, reason = "the Windows file names the cause of each refusal")
    )]
    pub(crate) fn new(reason: String, fix: Option<String>) -> NotPrivate {
        NotPrivate::because(Cause::OpenToOthers, reason, fix)
    }

    /// One of `cause`, with its reason and, when a line makes it private,
    /// that line.
    pub(crate) fn because(cause: Cause, reason: String, fix: Option<String>) -> NotPrivate {
        NotPrivate { cause, reason, fix }
    }

    /// Why, as a value.
    #[must_use]
    pub fn cause(&self) -> Cause {
        self.cause
    }

    /// Why, in a sentence that names the file or folder.
    #[must_use]
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// The line a person types on this system to make it open to their
    /// account alone, when one does; none when no line does, as for a link
    /// or a thing that is not a plain file. The part makes private what it
    /// makes and narrows the folders it is asked to make, so a person needs
    /// the line only for a file they put in place themselves that the
    /// program reads, such as the `env` file of `PROG-env-file`.
    #[must_use]
    pub fn fix(&self) -> Option<&str> {
        self.fix.as_deref()
    }

    /// As an error of kind `PermissionDenied` that holds it.
    pub(crate) fn into_error(self) -> io::Error {
        io::Error::new(io::ErrorKind::PermissionDenied, self)
    }

    /// The [`NotPrivate`] an error of this part holds, when it holds one.
    #[must_use]
    pub fn of(err: &io::Error) -> Option<&NotPrivate> {
        err.get_ref()
            .and_then(|inner| inner.downcast_ref::<NotPrivate>())
    }
}

impl fmt::Display for NotPrivate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.fix {
            Some(fix) => write!(f, "{}. Run: {fix}", self.reason),
            None => write!(f, "{}", self.reason),
        }
    }
}

impl std::error::Error for NotPrivate {}

/// Makes the new file `path`, open to this account alone from the moment it
/// exists, and opens it to be written. A file already there is never taken
/// over.
///
/// # Errors
///
/// When a file is already at `path`, its folder is not there, or the device
/// refuses.
pub fn make_private_file(path: &Path) -> io::Result<File> {
    this::make_private_file(path)
}

/// Makes the folder `path`, with any folder above it that is missing, each
/// open to this account alone from the moment it exists, so what is made in
/// them later is closed to others as well. A folder that is there already
/// is narrowed to this account; on Windows what inside it takes its entries
/// from it is narrowed with it.
///
/// # Errors
///
/// When the device refuses; and on Windows when the folder is itself a link
/// or a junction, or still open to others after it was narrowed: the error
/// holds a [`NotPrivate`] that says why.
pub fn make_private_folder(path: &Path) -> io::Result<()> {
    this::make_private_folder(path)
}

/// Makes the one new folder `path`, open to this account alone from the
/// moment it exists. A folder already there is never taken over, and the
/// folder above it must be there.
///
/// # Errors
///
/// `AlreadyExists` when something is already at `path`; when its folder is
/// not there, or the device refuses.
pub fn make_new_private_folder(path: &Path) -> io::Result<()> {
    this::make_new_private_folder(path)
}

/// Opens the file `path` to be read, when it is open to this account alone:
/// no other account may read it, write it, or run it. What is checked is the
/// file that is opened, never another put in its place.
///
/// # Errors
///
/// `NotFound` when no file is there; `PermissionDenied` holding a
/// [`NotPrivate`] when it is open to others; else the device's words.
pub fn open_private_file(path: &Path) -> io::Result<File> {
    this::open_private_file(path)
}

/// Whether the file `path` is open to this account alone: no other account
/// may read it, write it, or run it. A caller that then opens the file uses
/// [`open_private_file`], which checks the file it opens.
///
/// # Errors
///
/// When the file is not there or the device does not say.
pub fn is_private(path: &Path) -> io::Result<bool> {
    this::is_private(path)
}
