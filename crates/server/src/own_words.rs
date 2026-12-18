// SPDX-License-Identifier: LicenseRef-Proprietary
//! Thread Flow's own words: the documents a person or a character reads to
//! learn how Thread Flow works, shipped inside the program and laid out as a
//! folder a knowledge base can cover (`KB-own-words`). The folder is a copy;
//! the program holds the words.

use crate::disk::DiskFiles;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thread_flow_ports::Files;

const GLOSSARY: &str = include_str!("../../../design/glossary.md");
const README: &str = include_str!("../../../README.md");
const USING: &str = include_str!("../../../USING.md");
const WEAVER: &str = include_str!("../../../templates/characters/weaver.toml");

/// Where the weavecode reference starts in the weaver's prompt.
const WEAVECODE_HEADING: &str = "# Weavecode";

/// One document of the program's own words: its file name in the folder and
/// its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// The file's name in the laid-out folder.
    pub name: &'static str,
    /// The document's text.
    pub text: String,
}

/// The documents the program ships, by file name.
///
/// # Errors
///
/// When the weaver's template does not read or holds no weavecode reference.
pub fn documents() -> io::Result<Vec<Document>> {
    Ok(vec![
        Document {
            name: "README.md",
            text: README.to_owned(),
        },
        Document {
            name: "USING.md",
            text: USING.to_owned(),
        },
        Document {
            name: "glossary.md",
            text: GLOSSARY.to_owned(),
        },
        Document {
            name: "weavecode.md",
            text: weavecode()?,
        },
    ])
}

/// The revision of the documents the program ships: the SHA-256, in
/// lowercase hexadecimal, over each document in order, its name, a NUL
/// byte, its length in bytes as eight little-endian bytes, and its text.
/// One build of the program answers one revision, so a start indexes the
/// folder again only when the documents changed (`KB-start`).
///
/// # Errors
///
/// When a document does not read.
pub fn revision() -> io::Result<String> {
    let mut bytes = Vec::new();
    for document in documents()? {
        bytes.extend_from_slice(document.name.as_bytes());
        bytes.push(0);
        let length = u64::try_from(document.text.len()).map_err(io::Error::other)?;
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(document.text.as_bytes());
    }
    Ok(crate::weave_runs::sha256(&bytes))
}

/// The weavecode reference, cut from the weaver's prompt at its heading.
fn weavecode() -> io::Result<String> {
    let template: toml::Table = toml::from_str(WEAVER)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, format!("the weaver: {err}")))?;
    let prompt = template
        .get("prompt")
        .and_then(toml::Value::as_str)
        .unwrap_or_default();
    prompt
        .find(WEAVECODE_HEADING)
        .and_then(|start| prompt.get(start..))
        .map(str::to_owned)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "the weaver's prompt holds no weavecode reference",
            )
        })
}

/// Lays the documents out as files in `folder`, making it. A file whose
/// content already matches is left untouched, so its revision and its time
/// stay; a file there that the program no longer ships is removed.
///
/// # Errors
///
/// When a document does not read, or the device refuses a read, a write,
/// or a removal.
pub fn lay_out(folder: &Path) -> io::Result<PathBuf> {
    let documents = documents()?;
    let mut files = DiskFiles;
    for document in &documents {
        let path = folder.join(document.name);
        let same = match files.read(&path) {
            Ok(kept) => kept == document.text.as_bytes(),
            Err(err) if err.kind() == io::ErrorKind::NotFound => false,
            Err(err) => return Err(err),
        };
        if !same {
            files.write(&path, document.text.as_bytes())?;
        }
    }
    let shipped: BTreeSet<&str> = documents.iter().map(|document| document.name).collect();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let stale = entry
            .file_name()
            .to_str()
            .is_none_or(|name| !shipped.contains(name));
        if stale && entry.file_type()?.is_file() {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(folder.to_path_buf())
}
