// SPDX-License-Identifier: LicenseRef-Proprietary
//! Text a test compares with a baseline, shown as it reads on Unix, so one
//! baseline holds on every system (`design/notes/2026-12-17-every-system.md`:
//! one body of code; a baseline that holds a path or a program's name needs
//! no copy for each system).
//!
//! What differs by system in such a text is its form, never its meaning: the
//! places a test's run is given (the repository, a home, the temporary
//! folder), which are shown by fixed words; the separator of a path's parts,
//! shown as `/`; and the ending a program's file has (`.exe` on Windows),
//! dropped. A baseline is kept as a run on Unix writes it, and this is the
//! one function that brings a text of any system to that form.

use std::path::{MAIN_SEPARATOR, Path};

/// `text` as it reads on Unix:
///
/// - each place of `places` is shown by its word, in each form the text may
///   hold it: as this system writes it, with `/` or `\` between its parts,
///   in Windows' long form (`\\?\`), and each of those escaped as a Rust
///   string's `Debug` escapes it (`\\`); the longest place first;
/// - on a system whose separator is `\`, the rest of a path that starts at
///   one of those words, up to a space, a quote or a bracket, has `/`
///   between its parts, its escaped separators (`\\`) among them;
/// - each program of `programs` is shown by its name, without the ending
///   this system gives a program's file.
///
/// A path that starts nowhere a test named is left as it is: a test names
/// each place its run is given.
#[must_use]
pub fn as_on_unix(text: &str, places: &[(&Path, &str)], programs: &[&str]) -> String {
    let mut forms: Vec<(String, &str)> = places
        .iter()
        .flat_map(|(place, word)| forms_of(place).into_iter().map(move |form| (form, *word)))
        .collect();
    forms.sort_by_key(|(form, _)| std::cmp::Reverse(form.len()));
    let mut marked = text.to_owned();
    for (form, word) in &forms {
        marked = marked.replace(form.as_str(), &format!("{MARK}{word}{MARK}"));
    }
    let mut shown = separators_after_words(&marked);
    let ending = std::env::consts::EXE_SUFFIX;
    if !ending.is_empty() {
        for program in programs {
            shown = shown.replace(&format!("{program}{ending}"), program);
        }
    }
    shown
}

/// What marks a word put in for a place, until the separators after it are
/// shown: a character no text a test compares holds.
const MARK: char = '\u{1}';

/// Each form `place` may take in a text, none empty.
fn forms_of(place: &Path) -> Vec<String> {
    let written = place.display().to_string();
    let plain = written.strip_prefix(r"\\?\").unwrap_or(&written).to_owned();
    let mut forms = vec![
        written.clone(),
        plain.clone(),
        plain.replace('\\', "/"),
        plain.replace('/', "\\"),
        format!(r"\\?\{}", plain.replace('/', "\\")),
    ];
    let escaped: Vec<String> = forms.iter().map(|form| form.replace('\\', r"\\")).collect();
    forms.extend(escaped);
    forms.sort();
    forms.dedup();
    forms.retain(|form| !form.is_empty());
    forms
}

/// The marked text with its marks taken out, and, on a system whose
/// separator is `\`, `/` between the parts of the rest of each path that
/// starts at a marked word.
fn separators_after_words(marked: &str) -> String {
    let mut shown = String::with_capacity(marked.len());
    let mut chars = marked.chars().peekable();
    let mut in_word = false;
    let mut after_word = false;
    while let Some(here) = chars.next() {
        if here == MARK {
            in_word = !in_word;
            after_word = !in_word;
            continue;
        }
        if in_word {
            shown.push(here);
            continue;
        }
        if after_word && ends_a_path(here) {
            after_word = false;
        }
        if after_word && MAIN_SEPARATOR == '\\' && here == '\\' {
            if chars.peek() == Some(&'\\') {
                chars.next();
            }
            shown.push('/');
            continue;
        }
        shown.push(here);
    }
    shown
}

/// Whether `here` ends a path in a text: a space, a quote, a bracket, or a
/// sign that parts what a text lists.
fn ends_a_path(here: char) -> bool {
    here.is_whitespace() || "\"'`,;()[]{}<>".contains(here)
}
