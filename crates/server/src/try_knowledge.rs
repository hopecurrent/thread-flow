// SPDX-License-Identifier: LicenseRef-Proprietary
//! Trying the knowledge index by hand, with no model: a question goes to a
//! lexical index over Thread Flow's own words (`KB-own-words`), and each hit
//! comes back as a pointer with the lines it names read from the folder, as
//! `KB-authority` has a reader do. `cargo xtask knowledge` runs it.

use crate::own_words;
use crate::weave_runs::sha256;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thread_flow_persistence::knowledge_index::{CoveredFolder, SqliteKnowledgeIndex};
use thread_flow_ports::knowledge::{Hit, Knowledge};

/// The usage of the command.
pub const USAGE: &str = "usage: cargo xtask knowledge QUESTION... [--most N] [--data DIR]";

/// How many hits a question gets when `--most` is not given.
pub const MOST: usize = 3;

/// What an answer says when the index holds no hit.
pub const NOTHING: &str = "nothing found";

/// The knowledge base's id, and its one folder's.
const BASE: &str = "own-words";

/// One question as the command line asked it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The question, its words joined by one space.
    pub question: String,
    /// The most hits to print.
    pub most: usize,
    /// The data folder to keep the words and the index in, when one is given.
    pub data: Option<PathBuf>,
}

/// Reads the command line: the question's words, `--most N`, `--data DIR`.
///
/// # Errors
///
/// A sentence that says what the command line lacks or what it does not know.
pub fn read(args: &[String]) -> Result<Asked, String> {
    let mut words = Vec::new();
    let mut most = MOST;
    let mut data = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--most" => {
                most = rest
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--most needs a number")?;
            }
            "--data" => {
                data = Some(PathBuf::from(rest.next().ok_or("--data needs a folder")?));
            }
            option if option.starts_with("--") => return Err(format!("no option '{option}'")),
            word => words.push(word),
        }
    }
    if words.is_empty() {
        return Err(String::from("a question is needed"));
    }
    Ok(Asked {
        question: words.join(" "),
        most,
        data,
    })
}

/// The revision of the documents the program ships: the SHA-256 of their
/// names and texts, so the same words give the same revision and an index
/// run over them is a no-op (`KB-rebuild`).
///
/// # Errors
///
/// When a document does not read.
pub fn revision() -> io::Result<String> {
    let mut all = Vec::new();
    for document in own_words::documents()? {
        all.extend_from_slice(document.name.as_bytes());
        all.push(0);
        all.extend_from_slice(document.text.as_bytes());
        all.push(0);
    }
    Ok(sha256(&all))
}

/// Answers `question` from the program's own words kept under `data`: lays
/// the words out in `data/own-words`, indexes them in
/// `data/knowledge/own-words.sqlite`, searches, and gives the lines to
/// print: for each hit its rank, score, document and line range, then those
/// lines as the laid-out file holds them; or [`NOTHING`].
///
/// # Errors
///
/// When the words do not lay out, or the index does not open, fill or answer.
pub fn answer(data: &Path, question: &str, most: usize) -> io::Result<String> {
    let folder = own_words::lay_out(&data.join(BASE))?;
    let rev = revision()?;
    let root = folder.clone();
    let coverage = move |_: &str| {
        Ok(vec![CoveredFolder {
            folder: BASE.to_owned(),
            root: root.clone(),
            rev: rev.clone(),
        }])
    };
    let file = data.join("knowledge").join(format!("{BASE}.sqlite"));
    let mut index = SqliteKnowledgeIndex::open(&file)?.with_coverage(coverage);
    index.index(BASE)?;
    let hits = index.search(BASE, question, most)?;
    if hits.is_empty() {
        return Ok(NOTHING.to_owned());
    }
    let mut printed = String::new();
    for (place, hit) in hits.iter().enumerate() {
        if place > 0 {
            printed.push('\n');
        }
        // Writing to a String does not fail.
        let _written = writeln!(
            printed,
            "{}. {}:{}-{}  score {:.3}",
            place + 1,
            hit.path,
            hit.lines.start,
            hit.lines.end,
            hit.score
        );
        for line in lines_of(&folder, hit)? {
            let _written = writeln!(printed, "    {line}");
        }
    }
    Ok(printed.trim_end().to_owned())
}

/// The lines a hit names, read from its file in `folder`.
fn lines_of(folder: &Path, hit: &Hit) -> io::Result<Vec<String>> {
    let text = fs::read_to_string(folder.join(&hit.path))?;
    Ok(text
        .lines()
        .skip(hit.lines.start.saturating_sub(1))
        .take(hit.lines.end + 1 - hit.lines.start.max(1))
        .map(str::to_owned)
        .collect())
}
