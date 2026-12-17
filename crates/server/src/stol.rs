// SPDX-License-Identifier: LicenseRef-Proprietary
//! The `stol` binary Thread Flow runs weaves with: the one release it comes
//! from, the checksum of each of that release's assets, and where the binary
//! is kept (`WEAVE-pin`, `specs/11-weaves.md`; `design/seams/weaves.md`,
//! "Running a weave").
//!
//! The release is written once, in `stol.pin` at the root of the tree, and
//! read into the build from there. `cargo xtask stol` fetches it, and reads
//! this same file as its own module, so the tooling and the server agree on
//! the pin and on the path. Nothing here starts a process or reads a
//! network.

use std::fmt;
use std::path::{Path, PathBuf};

/// `stol.pin` as the tree holds it.
const WRITTEN: &str = include_str!("../../../stol.pin");

/// The folder of the kept binaries, in the data folder.
pub const FOLDER: &str = "stol";

/// The program's name: the release's assets are named for it, and its
/// kept file is named for it as this system names a program's file
/// ([`binary`]).
pub const BINARY: &str = "stol";

/// How long a SHA-256 is, written in hexadecimal.
const SUM: usize = 64;

/// The release `stol` comes from: its tag, and the SHA-256 of each asset
/// the pin names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// The release's tag.
    tag: String,
    /// Each asset's name and its SHA-256, as the pin writes them.
    sums: Vec<(String, String)>,
}

/// Why the pin as written is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotAPin {
    /// No line names a release.
    Nothing,
    /// The first line is not a release's tag.
    NotATag(String),
    /// A line after the tag is not a SHA-256 and an asset's name.
    NotASum(String),
    /// Two lines name this asset.
    Twice(String),
    /// No line holds the checksum of this asset.
    NoSum(String),
}

impl fmt::Display for NotAPin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotAPin::Nothing => write!(f, "stol.pin names no release"),
            NotAPin::NotATag(found) => write!(
                f,
                "stol.pin: '{found}' is not a release's tag: the pin is a tag such as v0.1.0, \
                 a v and then a number, never a branch or a bare commit"
            ),
            NotAPin::NotASum(found) => write!(
                f,
                "stol.pin: '{found}' is not an asset's checksum: a line after the tag is a \
                 SHA-256, {SUM} characters of 0-9 and a-f, and then the asset's name"
            ),
            NotAPin::Twice(asset) => write!(f, "stol.pin names the asset {asset} twice"),
            NotAPin::NoSum(asset) => write!(f, "stol.pin holds no checksum for the asset {asset}"),
        }
    }
}

impl std::error::Error for NotAPin {}

/// Whether `word` is a release's tag: a `v`, a digit, and then only letters,
/// digits, `.`, `-`, and `+`, so it is one folder's name and no commit id.
fn is_a_tag(word: &str) -> bool {
    let mut bytes = word.bytes();
    bytes.next() == Some(b'v')
        && bytes.next().is_some_and(|byte| byte.is_ascii_digit())
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
}

/// Whether `word` is a SHA-256 in lowercase hexadecimal.
fn is_a_sum(word: &str) -> bool {
    word.len() == SUM
        && word
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

impl Pin {
    /// Reads a pin as `stol.pin` writes it, among blank lines and lines that
    /// start with `#`: the release's tag, and then a line for each asset,
    /// its SHA-256 and its name.
    pub fn read(written: &str) -> Result<Pin, NotAPin> {
        let mut lines = written
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'));
        let tag = lines.next().ok_or(NotAPin::Nothing)?;
        if !is_a_tag(tag) {
            return Err(NotAPin::NotATag(tag.to_owned()));
        }
        let mut sums: Vec<(String, String)> = Vec::new();
        for line in lines {
            let mut words = line.split_whitespace();
            let (Some(sum), Some(asset), None) = (words.next(), words.next(), words.next()) else {
                return Err(NotAPin::NotASum(line.to_owned()));
            };
            if !is_a_sum(sum) {
                return Err(NotAPin::NotASum(line.to_owned()));
            }
            if sums.iter().any(|(named, _)| named == asset) {
                return Err(NotAPin::Twice(asset.to_owned()));
            }
            sums.push((asset.to_owned(), sum.to_owned()));
        }
        Ok(Pin {
            tag: tag.to_owned(),
            sums,
        })
    }

    /// The pin this tree was built with.
    pub fn of_the_tree() -> Result<Pin, NotAPin> {
        Pin::read(WRITTEN)
    }

    /// The release's tag.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.tag
    }

    /// The SHA-256 the pin holds for the asset named `asset`. An asset the
    /// pin does not name has none, and is refused.
    pub fn sum(&self, asset: &str) -> Result<&str, NotAPin> {
        self.sums
            .iter()
            .find(|(named, _)| named == asset)
            .map(|(_, sum)| sum.as_str())
            .ok_or_else(|| NotAPin::NoSum(asset.to_owned()))
    }
}

/// Where the binary of the release `pin` is kept under the data folder
/// `data`: `DATA/stol/TAG/stol`, `stol.exe` on Windows, so another pin is
/// another file. The file's name is the one this system gives the program
/// `stol` ([`thread_flow_system::program_file_name`]), here once for the
/// server, the sandbox, and `cargo xtask stol`, which reads this file as
/// its own module.
#[must_use]
pub fn binary(data: &Path, pin: &Pin) -> PathBuf {
    data.join(FOLDER)
        .join(pin.id())
        .join(thread_flow_system::program_file_name(BINARY))
}

/// The binary for a pin, and whether it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    /// The pin it comes from.
    pub pin: Pin,
    /// Where the binary is kept.
    pub path: PathBuf,
    /// Whether a file is there.
    pub here: bool,
}

/// Where the binary of the release `pin` is under `data`, and whether it is
/// there.
#[must_use]
pub fn built_at(data: &Path, pin: Pin) -> Built {
    let path = binary(data, &pin);
    let here = path.is_file();
    Built { pin, path, here }
}

/// Where the binary for this tree's pin is under the data folder `data`, and
/// whether it is there. It fetches nothing: `cargo xtask stol` does.
pub fn built(data: &Path) -> Result<Built, NotAPin> {
    Pin::of_the_tree().map(|pin| built_at(data, pin))
}
