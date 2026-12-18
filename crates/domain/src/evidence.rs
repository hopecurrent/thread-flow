// SPDX-License-Identifier: LicenseRef-Proprietary
//! Evidence: the pointer a card carries for what a character said about it
//! (`TASK-evidence`). It is text a person can open, never a model's
//! confidence.

use std::fmt;
use std::str::FromStr;

/// The most bytes in one evidence pointer.
pub const EVIDENCE_BYTES: usize = 500;

/// A pointer a person can open: a file at a revision and lines, a requirement
/// or decision id present in a folder, or a command and the digest of its
/// output.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
pub struct Evidence(String);

/// Why a text is not evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadEvidence(pub String);

impl fmt::Display for BadEvidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the evidence {:?} is empty, over {EVIDENCE_BYTES} bytes, or holds a control character",
            self.0
        )
    }
}

impl std::error::Error for BadEvidence {}

impl Evidence {
    /// `text` as evidence, when it is 1 to [`EVIDENCE_BYTES`] bytes of UTF-8
    /// with no control character.
    ///
    /// # Errors
    ///
    /// [`BadEvidence`] when it is empty, too long, or holds a control
    /// character.
    pub fn new(text: &str) -> Result<Evidence, BadEvidence> {
        let text = text.trim();
        if text.is_empty() || text.len() > EVIDENCE_BYTES || text.chars().any(char::is_control) {
            return Err(BadEvidence(text.to_owned()));
        }
        Ok(Evidence(text.to_owned()))
    }

    /// The pointer, as the person reads it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The pointer under the name a view uses.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.0
    }

    /// The pointer's file part, when it is a file pointer.
    #[must_use]
    pub fn pointer(&self) -> Option<Pointer> {
        Pointer::parse(&self.0)
    }

    /// The revision the pointer names, when it names one.
    #[must_use]
    pub fn rev(&self) -> Option<&str> {
        let at = self.0.rfind('@')?;
        let after = &self.0[at.saturating_add(1)..];
        let rev = match after.rfind(':') {
            Some(colon) => &after[..colon],
            None => after,
        };
        (!rev.is_empty()).then_some(rev)
    }

    /// The path the pointer names, when it is a file pointer.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        let at = self.0.rfind('@')?;
        let before = &self.0[..at];
        Some(match before.split_once('/') {
            Some((_, path)) => path,
            None => before,
        })
    }

    /// The pointer for `path` at `rev`, over `start` through `end`.
    ///
    /// # Errors
    ///
    /// [`BadEvidence`] when the result is not allowable evidence.
    pub fn file(
        folder: &str,
        path: &str,
        rev: &str,
        start: usize,
        end: usize,
    ) -> Result<Evidence, BadEvidence> {
        let lines = if start == end {
            start.to_string()
        } else {
            format!("{start}-{end}")
        };
        let folder = folder.trim_matches('/');
        let path = path.trim_matches('/');
        let text = if folder.is_empty() {
            format!("{path}@{rev}:{lines}")
        } else {
            format!("{folder}/{path}@{rev}:{lines}")
        };
        Evidence::new(&text)
    }
}

impl fmt::Display for Evidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Evidence {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for Evidence {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl FromStr for Evidence {
    type Err = BadEvidence;

    fn from_str(text: &str) -> Result<Evidence, BadEvidence> {
        Evidence::new(text)
    }
}

/// A line range a pointer writes: `10`, `10-20`, `L10-L20`, or `10..20`,
/// numbered from 1, with the last line not before the first.
#[must_use]
pub fn parse_lines(text: &str) -> Option<(usize, usize)> {
    let text = text
        .trim()
        .trim_start_matches('L')
        .trim_start_matches('#')
        .replace("..", "-")
        .replace(':', "-");
    let (start, end) = text
        .split_once('-')
        .map_or((text.as_str(), text.as_str()), |(start, end)| (start, end));
    let start = start.trim().parse::<usize>().ok()?;
    let end = end.trim().parse::<usize>().ok()?;
    (start > 0 && end >= start).then_some((start, end))
}

/// One file pointer: a folder, a path in it, the revision, and the lines.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pointer {
    /// The folder resource, or its name as the pointer writes it.
    pub folder: String,
    /// The path relative to the folder's root.
    pub path: String,
    /// The revision the file is read at.
    pub rev: String,
    /// The first line, numbered from 1, when the pointer names lines.
    pub start: Option<usize>,
    /// The last line, numbered from 1, when the pointer names lines.
    pub end: Option<usize>,
}

impl Pointer {
    /// The file pointer `text` names, when it names one: `folder/path@rev`
    /// with a line range, `:start`, or none.
    #[must_use]
    pub fn parse(text: &str) -> Option<Pointer> {
        let at = text.rfind('@')?;
        let before = &text[..at];
        let after = &text[at.saturating_add(1)..];
        let (rev, lines) = match after.rfind(':') {
            Some(colon) => (&after[..colon], Some(&after[colon.saturating_add(1)..])),
            None => (after, None),
        };
        if rev.trim().is_empty() {
            return None;
        }
        let (folder, path) = match before.split_once('/') {
            Some((folder, path)) => (folder, path),
            None => ("", before),
        };
        let path = path.trim_matches('/');
        if path.is_empty() || path.split('/').any(|part| part == "..") {
            return None;
        }
        let (start, end) = match lines {
            None => (None, None),
            Some(lines) if lines.trim().is_empty() => (None, None),
            Some(lines) => {
                let (start, end) = parse_lines(lines)?;
                (Some(start), Some(end))
            }
        };
        Some(Pointer {
            folder: folder.to_owned(),
            path: path.to_owned(),
            rev: rev.to_owned(),
            start,
            end,
        })
    }

    /// The pointer as a person reads it.
    #[must_use]
    pub fn text(&self) -> String {
        let lines = match (self.start, self.end) {
            (Some(start), Some(end)) if start == end => format!(":{start}"),
            (Some(start), Some(end)) => format!(":{start}-{end}"),
            _ => String::new(),
        };
        if self.folder.is_empty() {
            format!("{}@{}{lines}", self.path, self.rev)
        } else {
            format!("{}/{}@{}{lines}", self.folder, self.path, self.rev)
        }
    }
}
