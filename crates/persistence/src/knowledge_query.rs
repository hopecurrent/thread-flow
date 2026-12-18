// SPDX-License-Identifier: LicenseRef-Proprietary
//! A query for the knowledge index, made safe: any text, from a person or a
//! model, becomes an FTS5 `MATCH` expression that FTS5 cannot read as syntax.
//!
//! The text is split into words: a word is a run of alphanumeric characters
//! in Unicode's sense, so CJK, accented letters and digits are kept, and
//! everything else (spaces, punctuation, emoji, and every character FTS5
//! reads as syntax: `"`, `*`, `:`, `^`, `-`, `+`, `(`, `)`, `{`, `}`) only
//! separates words. A word that is a bare FTS5 operator (`AND`, `OR`, `NOT`,
//! `NEAR`) is dropped. A repeated word is kept once. Each word left is
//! quoted as an FTS5 string, and the words are joined with `OR`.
//!
//! `OR`, not `AND` (FTS5's implicit join): with `AND`, one word the passage
//! lacks hides it, and a long question from a model finds nothing. With
//! `OR`, a passage holding any of the words matches, and FTS5's `bm25` rank
//! puts the passages holding more of them, and rarer ones, first.

/// The most words a query keeps; the words after are dropped. It bounds the
/// expression FTS5 parses and the terms it looks up, whatever was pasted.
pub const WORDS_MOST: usize = 32;

/// The bare words FTS5 reads as operators.
const OPERATORS: [&str; 4] = ["AND", "OR", "NOT", "NEAR"];

/// The FTS5 `MATCH` expression for `text`: its words, each quoted, joined
/// with `OR`, at most [`WORDS_MOST`] of them. `None` when `text` holds no
/// word, so the caller asks nothing rather than everything.
#[must_use]
pub fn match_expression(text: &str) -> Option<String> {
    let mut words: Vec<&str> = Vec::new();
    for word in text
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty() && !OPERATORS.contains(word))
    {
        if words.len() == WORDS_MOST {
            break;
        }
        if !words.contains(&word) {
            words.push(word);
        }
    }
    if words.is_empty() {
        return None;
    }
    let quoted: Vec<String> = words
        .iter()
        .map(|word| format!("\"{}\"", word.replace('"', "\"\"")))
        .collect();
    Some(quoted.join(" OR "))
}
