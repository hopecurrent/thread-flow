// SPDX-License-Identifier: LicenseRef-Proprietary
//! What a character reads when it looks something up in Thread Flow's own
//! words with the tool `look-up` (`specs/03-service.md`, `RUN-look-up`).
//!
//! The index answers pointers (`KB-hit`); the core reads each passage from
//! the laid-out document at the hit's lines (`KB-authority`), and this module
//! says where each is from and fits them in a budget a small local model can
//! hold. Where a passage is from is its document's name and the headings it
//! sits under, or the term its table row defines: never a path on the device
//! (`C-ai-unlinkable`).

/// The id of the knowledge base the program ships over its own words, and
/// of the document set it covers (`KB-builtin`).
pub const OWN_WORDS: &str = "own-words";

/// The tool's name, as the model and the permissions check know it.
pub const LOOK_UP: &str = "look-up";

/// The most passages one answer holds.
pub const PASSAGES_MOST: usize = 3;

/// The most bytes one answer holds, the lines that say where each passage is
/// from included, before the words that say a passage was cut.
pub const ANSWER_BYTES: usize = 1_500;

/// The fewest bytes of a passage's text worth giving: a passage with less
/// room left than this is left out.
pub const PASSAGE_LEAST: usize = 120;

/// What the answer says when the index holds no passage for the words.
pub const NOTHING: &str = "Nothing was found in Thread Flow's own words for that.";

/// What the answer says while the start's index run has not ended.
pub const NOT_READY: &str =
    "Thread Flow's own words are not indexed yet. Try again in a moment, or answer without them.";

/// What ends a passage the budget cut.
pub const CUT: &str = "[the passage was cut here]";

/// What joins the headings a passage sits under.
const HEADINGS_JOIN: &str = " / ";

/// The most words a table row's first cell holds to be read as the term
/// the row defines.
const TERM_WORDS: usize = 4;

/// One passage found, read from its document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The document's file name in the laid-out folder.
    pub document: String,
    /// What it is about, as [`about`] gives it.
    pub about: About,
    /// Its lines, as the document holds them.
    pub text: String,
}

/// What one passage is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    /// The headings it sits under, outermost first.
    Headings(Vec<String>),
    /// The term its table row defines.
    Term(String),
}

impl About {
    /// The words a model reads: the headings joined, or the term.
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            About::Headings(all) => all.join(HEADINGS_JOIN),
            About::Term(term) => term.clone(),
        }
    }
}

/// What the passage on lines `start` through `end` of `document` is about,
/// both numbered from 1: the term its row defines when it is one row of a
/// table's body, or else the headings over its first line that is neither a
/// heading nor blank. A line in a fenced block is never a heading. These are
/// the marks the index cuts passages at, so a passage's title and this agree.
#[must_use]
pub fn about(document: &str, start: usize, end: usize) -> About {
    let lines: Vec<&str> = document.lines().collect();
    let first = start.saturating_sub(1);
    let last = end.saturating_sub(1).min(lines.len().saturating_sub(1));
    let mut fenced = false;
    let mut headings: Vec<(usize, String)> = Vec::new();
    let mut body = false;
    for (at, line) in lines.iter().enumerate().take(last.saturating_add(1)) {
        let row = !fenced && line.trim_start().starts_with('|');
        let fence = {
            let bare = line.trim_start();
            bare.starts_with("```") || bare.starts_with("~~~")
        };
        let heading = (!fenced && !fence).then(|| heading(line)).flatten();
        if fence {
            fenced = !fenced;
        }
        if let Some((level, text)) = heading.clone() {
            headings.retain(|(over, _)| *over < level);
            headings.push((level, text));
        }
        let defines = if !row {
            body = false;
            None
        } else if body {
            term(line)
        } else {
            body = separator(line)
                && at
                    .checked_sub(1)
                    .and_then(|before| lines.get(before))
                    .is_some_and(|before| before.trim_start().starts_with('|'));
            None
        };
        if at < first {
            continue;
        }
        if start == end
            && let Some(term) = defines
        {
            return About::Term(term);
        }
        if (heading.is_none() && !line.trim().is_empty()) || at == last {
            return About::Headings(headings.into_iter().map(|(_, text)| text).collect());
        }
    }
    About::Headings(Vec::new())
}

/// A line's level and text when it is a heading: up to three spaces, one to
/// six `#`, then a space or the line's end.
fn heading(line: &str) -> Option<(usize, String)> {
    let rest = line.trim_start_matches(' ');
    if line.len().saturating_sub(rest.len()) > 3 {
        return None;
    }
    let after = rest.trim_start_matches('#');
    let level = rest.len().saturating_sub(after.len());
    if !(1..=6).contains(&level) || after.chars().next().is_some_and(|one| !one.is_whitespace()) {
        return None;
    }
    let text = after.trim().trim_end_matches('#').trim_end();
    Some((level, text.to_owned()))
}

/// Whether a line is a table's separator row, as `|---|:--|`.
fn separator(line: &str) -> bool {
    let bare = line.trim();
    bare.contains('-') && bare.chars().all(|one| "|-: \t".contains(one))
}

/// The term a table row defines: its first cell, without code or emphasis
/// marks, when that holds one to [`TERM_WORDS`] words.
fn term(line: &str) -> Option<String> {
    let cell = line.trim_start().strip_prefix('|')?.split('|').next()?;
    let term = cell.trim().trim_matches(['`', '*', '_']).trim();
    (1..=TERM_WORDS)
        .contains(&term.split_whitespace().count())
        .then(|| term.to_owned())
}

/// The answer to one look-up: each passage, most relevant first, after a
/// line that says where it is from, within [`ANSWER_BYTES`]; a passage the
/// budget cuts ends with [`CUT`], and one with less than [`PASSAGE_LEAST`]
/// bytes of room is left out. [`NOTHING`] when nothing was found.
#[must_use]
pub fn answer(found: &[Found]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut used = 0_usize;
    for one in found.iter().take(PASSAGES_MOST) {
        let about = one.about.words();
        let from = match (&one.about, about.is_empty()) {
            (_, true) => format!("From {}:", one.document),
            (About::Term(_), false) => format!("From {}, the term \"{about}\":", one.document),
            (About::Headings(_), false) => format!("From {}, under \"{about}\":", one.document),
        };
        let text = one.text.trim_end();
        let room = ANSWER_BYTES
            .saturating_sub(used)
            .saturating_sub(from.len().saturating_add(1));
        if room < PASSAGE_LEAST.min(text.len()) || text.is_empty() {
            break;
        }
        let part = if text.len() <= room {
            format!("{from}\n{text}")
        } else {
            let at = (0..=room)
                .rev()
                .find(|at| text.is_char_boundary(*at))
                .unwrap_or(0);
            let kept = text.get(..at).unwrap_or_default();
            format!("{from}\n{}\n{CUT}", kept.trim_end())
        };
        used = used.saturating_add(part.len()).saturating_add(2);
        parts.push(part);
    }
    if parts.is_empty() {
        return NOTHING.to_owned();
    }
    parts.join("\n\n")
}
