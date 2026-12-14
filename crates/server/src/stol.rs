// SPDX-License-Identifier: LicenseRef-Proprietary
//! The `stol` binary Thread Flow runs weaves with: the one commit it is
//! built from, and where the built binary is kept (`WEAVE-pin`,
//! `specs/11-weaves.md`; `design/seams/weaves.md`, "Running a weave").
//!
//! The commit is written once, in `stol.pin` at the root of the tree, and
//! read into the build from there. `cargo xtask stol` fetches and builds it,
//! and reads this same file as its own module, so the tooling and the server
//! agree on the pin and on the path. Nothing here starts a process.

use std::fmt;
use std::path::{Path, PathBuf};

/// `stol.pin` as the tree holds it.
const WRITTEN: &str = include_str!("../../../stol.pin");

/// The folder of the built binaries, in the data folder.
pub const FOLDER: &str = "stol";

/// The binary's name, in its commit's folder.
pub const BINARY: &str = "stol";

/// How long a full commit id is.
const FULL: usize = 40;

/// The commit `stol` is built from: a full commit id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin(String);

/// Why the pin as written is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotAPin {
    /// No line names a commit.
    Nothing,
    /// More than one line names a commit.
    Several,
    /// The line is not a full commit id.
    NotFull(String),
}

impl fmt::Display for NotAPin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotAPin::Nothing => write!(f, "stol.pin names no commit"),
            NotAPin::Several => write!(f, "stol.pin names more than one commit"),
            NotAPin::NotFull(found) => write!(
                f,
                "stol.pin: '{found}' is not a full commit id: the pin is {FULL} characters of \
                 0-9 and a-f, never a branch, a tag, or a short id"
            ),
        }
    }
}

impl std::error::Error for NotAPin {}

impl Pin {
    /// Reads a pin as `stol.pin` writes it: one line that is a full commit
    /// id, among blank lines and lines that start with `#`.
    pub fn read(written: &str) -> Result<Pin, NotAPin> {
        let mut lines = written
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'));
        let line = lines.next().ok_or(NotAPin::Nothing)?;
        if lines.next().is_some() {
            return Err(NotAPin::Several);
        }
        let full = line.len() == FULL
            && line
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        if full {
            Ok(Pin(line.to_owned()))
        } else {
            Err(NotAPin::NotFull(line.to_owned()))
        }
    }

    /// The pin this tree was built with.
    pub fn of_the_tree() -> Result<Pin, NotAPin> {
        Pin::read(WRITTEN)
    }

    /// The commit id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.0
    }
}

/// Where the binary built at `pin` is kept under the data folder `data`:
/// `DATA/stol/COMMIT/stol`, so another pin is another file.
#[must_use]
pub fn binary(data: &Path, pin: &Pin) -> PathBuf {
    data.join(FOLDER).join(pin.id()).join(BINARY)
}

/// The binary for a pin, and whether it is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    /// The pin it is built from.
    pub pin: Pin,
    /// Where the binary is kept.
    pub path: PathBuf,
    /// Whether a file is there.
    pub here: bool,
}

/// Where the binary built at `pin` is under `data`, and whether it is there.
#[must_use]
pub fn built_at(data: &Path, pin: Pin) -> Built {
    let path = binary(data, &pin);
    let here = path.is_file();
    Built { pin, path, here }
}

/// Where the binary for this tree's pin is under the data folder `data`, and
/// whether it is there. It builds nothing: `cargo xtask stol` does.
pub fn built(data: &Path) -> Result<Built, NotAPin> {
    Pin::of_the_tree().map(|pin| built_at(data, pin))
}
