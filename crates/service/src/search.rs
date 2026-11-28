// SPDX-License-Identifier: LicenseRef-Proprietary
//! Finding files by a glob and searching their contents, for the `find` and
//! `grep` tools. The core does both over the card's view of its
//! source, since the model host cannot see the files.

use globset::{Glob, GlobMatcher};
use regex::{Regex, RegexBuilder};
use std::path::Path;

/// The most lines an answer holds; past it, the answer says more were left
/// out.
pub const LINES_MOST: usize = 200;

/// The most bytes of one matching line an answer shows.
pub const LINE_SHOWN: usize = 300;

/// A glob over paths relative to the folder searched. A pattern with no
/// `/` matches a file's name at any depth, as `find` and `fd` take it.
///
/// # Errors
///
/// Why, when the pattern is not a glob.
pub fn glob(pattern: &str) -> Result<GlobMatcher, String> {
    let pattern = pattern.trim_start_matches("./");
    let whole = if pattern.contains('/') {
        pattern.to_owned()
    } else {
        format!("**/{pattern}")
    };
    Glob::new(&whole)
        .map(|glob| glob.compile_matcher())
        .map_err(|err| format!("the pattern is not a glob: {err}"))
}

/// A search pattern: a regular expression, or the text itself when
/// `literal`.
///
/// # Errors
///
/// Why, when the pattern is not a regular expression.
pub fn pattern(text: &str, literal: bool, ignore_case: bool) -> Result<Regex, String> {
    let source = if literal {
        regex::escape(text)
    } else {
        text.to_owned()
    };
    RegexBuilder::new(&source)
        .case_insensitive(ignore_case)
        .size_limit(1 << 20)
        .build()
        .map_err(|err| format!("the pattern is not a regular expression: {err}"))
}

/// The start of `line`, cut at a character's edge to [`LINE_SHOWN`] bytes.
#[must_use]
pub fn shown(line: &str) -> &str {
    if line.len() <= LINE_SHOWN {
        return line;
    }
    let mut end = LINE_SHOWN;
    while !line.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    &line[..end]
}

/// Each line of `text` that matches, as `path:line:text`, numbered from 1.
#[must_use]
pub fn matches(path: &Path, text: &str, pattern: &Regex) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| pattern.is_match(line))
        .map(|(at, line)| {
            format!(
                "{}:{}:{}",
                path.display(),
                at.saturating_add(1),
                shown(line)
            )
        })
        .collect()
}
