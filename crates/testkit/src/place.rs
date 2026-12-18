// SPDX-License-Identifier: LicenseRef-Proprietary
//! The real place of a test's folder, as a person's tools name it.
//!
//! A test makes its folders under the system's temporary folder, which on a
//! Mac is itself behind a link, so a test takes the real place before it
//! compares one with what the program says. The standard library's real
//! place of a folder on a lettered disk is written in the long form a
//! program may ask the system for (`\\?\C:\...`), which `sh` and the
//! programs a script runs do not read; the same place in its plain form
//! (`C:\...`) is what they read, and what a person types. The form is read
//! from the path's own parts, so this holds the same on every system.
//!
//! A link, and a folder this account may not write in, are made as each
//! system makes them, in one function for each system with one signature,
//! as the system part writes a thing it offers (decision 0025).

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

/// Makes `at` a link to the file or folder `target`, as a person's system
/// makes one.
///
/// # Errors
///
/// When the system refuses: Windows makes a link only for an account it
/// lets, an administrator's or one on a device in developer mode.
pub fn link(target: impl AsRef<Path>, at: impl AsRef<Path>) -> io::Result<()> {
    this::link(target.as_ref(), at.as_ref())
}

/// `start` and then a unit the system's names may hold that is no text, so
/// the whole is a name a program is handed and cannot read as text.
#[must_use]
pub fn not_text(start: &str) -> std::ffi::OsString {
    this::not_text(start)
}

/// Makes the folder `path`, with any missing above it, so that a file made
/// in it the ordinary way (`std::fs::write`) is open to other accounts on the
/// device, as each system does it for a folder a person shares: on Unix a
/// folder of mode 0755, in which a file takes the mode 0644 that lets others
/// read it; on Windows an entry for the device's users (`*S-1-5-32-545`)
/// that each file made in it takes from it.
///
/// # Panics
///
/// When the system does not make it so: the test cannot go on.
pub fn shared_folder(path: impl AsRef<Path>) {
    let path = path.as_ref();
    std::fs::create_dir_all(path).expect("the folder can be made");
    this::share(path).expect("the folder is shared with the device's users");
}

/// Gives the device's users (`*S-1-5-32-545` on Windows, the group and
/// others on Unix) the right to read the file or folder `path`, given to it
/// directly, as a person does with `icacls /grant` or `chmod`.
///
/// # Panics
///
/// When the system does not make it so: the test cannot go on.
pub fn let_others_read(path: impl AsRef<Path>) {
    this::let_others_read(path.as_ref()).expect("others are let read it");
}

/// The folder `folder`, which is there, opened as a stream that a program
/// handed it as its standard input fails to read on the first read: a
/// folder holds no bytes to read on any system. Windows opens a folder only
/// with the flag that asks for it (`FILE_FLAG_BACKUP_SEMANTICS`).
///
/// # Errors
///
/// When the system does not open the folder.
pub fn folder_as_a_stream(folder: impl AsRef<Path>) -> std::io::Result<std::fs::File> {
    this::folder_as_a_stream(folder.as_ref())
}

/// A folder this account may read and may not write in, until the value
/// is dropped: a new file cannot be made in it, and none in it replaced.
#[derive(Debug)]
pub struct Locked {
    folder: PathBuf,
}

impl Locked {
    /// Locks the folder `folder`, which is there.
    ///
    /// # Panics
    ///
    /// When the system does not lock it: the test cannot go on.
    #[must_use]
    pub fn folder(folder: impl AsRef<Path>) -> Locked {
        let folder = folder.as_ref().to_path_buf();
        this::lock(&folder).expect("the folder is locked");
        Locked { folder }
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        // A test's folder that stays locked is removed by no one; the
        // test has its answer either way.
        drop(this::unlock(&self.folder));
    }
}

#[cfg(unix)]
mod this {
    use std::io;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;

    pub(super) fn link(target: &Path, at: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(target, at)
    }

    /// A byte that starts no character of UTF-8.
    pub(super) fn not_text(start: &str) -> std::ffi::OsString {
        use std::os::unix::ffi::OsStringExt as _;
        let mut bytes = start.as_bytes().to_vec();
        bytes.push(0xff);
        std::ffi::OsString::from_vec(bytes)
    }

    /// Mode 0555: read and enter, and nothing written.
    pub(super) fn lock(folder: &Path) -> io::Result<()> {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555))
    }

    pub(super) fn unlock(folder: &Path) -> io::Result<()> {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755))
    }

    /// A folder opens as a file does, and its first read fails.
    pub(super) fn folder_as_a_stream(folder: &Path) -> io::Result<std::fs::File> {
        std::fs::File::open(folder)
    }

    /// Mode 0755: what a file made in it takes is its own mode, 0644 under
    /// the usual mask, which lets others read it.
    pub(super) fn share(folder: &Path) -> io::Result<()> {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755))
    }

    /// The group's and others' read bits added to the mode.
    pub(super) fn let_others_read(path: &Path) -> io::Result<()> {
        let mode = std::fs::metadata(path)?.permissions().mode();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o044))
    }
}

#[cfg(windows)]
mod this {
    use std::io;
    use std::path::Path;
    use std::process::{Command, Stdio};

    pub(super) fn link(target: &Path, at: &Path) -> io::Result<()> {
        if target.is_dir() {
            std::os::windows::fs::symlink_dir(target, at)
        } else {
            std::os::windows::fs::symlink_file(target, at)
        }
    }

    /// Half of a pair of UTF-16 units, alone.
    pub(super) fn not_text(start: &str) -> std::ffi::OsString {
        use std::os::windows::ffi::OsStringExt as _;
        let mut units: Vec<u16> = start.encode_utf16().collect();
        units.push(0xD800);
        std::ffi::OsString::from_wide(&units)
    }

    /// An entry that denies this account the writing of the folder's data
    /// and the deleting of what is in it, put first on its access list by
    /// `icacls`, which every Windows has: no safe call of this workspace
    /// writes an access list.
    pub(super) fn lock(folder: &Path) -> io::Result<()> {
        icacls(folder, &["/deny", &format!("{}:(W,DC)", account())])
    }

    /// The denying entry taken away.
    pub(super) fn unlock(folder: &Path) -> io::Result<()> {
        icacls(folder, &["/remove:d", &account()])
    }

    /// The device's users (`BUILTIN\Users`), named by their SID so the
    /// name holds in any language.
    const USERS: &str = "*S-1-5-32-545";

    /// `FILE_FLAG_BACKUP_SEMANTICS`, without which Windows opens no folder.
    const A_FOLDER: u32 = 0x0200_0000;

    /// The folder opened to be read, with the flag a folder needs.
    pub(super) fn folder_as_a_stream(folder: &Path) -> io::Result<std::fs::File> {
        use std::os::windows::fs::OpenOptionsExt as _;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(A_FOLDER)
            .open(folder)
    }

    /// An entry for the device's users, read and run, that each file and
    /// folder made inside takes from it.
    pub(super) fn share(folder: &Path) -> io::Result<()> {
        icacls(folder, &["/grant", &format!("{USERS}:(OI)(CI)(RX)")])
    }

    /// An entry for the device's users, read, given to `path` directly.
    pub(super) fn let_others_read(path: &Path) -> io::Result<()> {
        icacls(path, &["/grant", &format!("{USERS}:(R)")])
    }

    fn account() -> String {
        std::env::var("USERNAME").unwrap_or_default()
    }

    fn icacls(folder: &Path, words: &[&str]) -> io::Result<()> {
        let status = Command::new("icacls")
            .arg(folder)
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("icacls ended with {status}")))
        }
    }
}
