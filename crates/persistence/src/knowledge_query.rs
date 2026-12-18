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
//!
//! The same words, joined, are the [`exact_title`] a passage holds when it is
//! about exactly what was asked; the index puts such a passage first.

/// The most words a query keeps; the words after are dropped. It bounds the
/// expression FTS5 parses and the terms it looks up, whatever was pasted.
pub const WORDS_MOST: usize = 32;

/// The bare words FTS5 reads as operators.
const OPERATORS: [&str; 4] = ["AND", "OR", "NOT", "NEAR"];

/// English function words: question words, articles, auxiliaries, pronouns
/// and common prepositions, and the words that ask what a word means ("what
/// does rests mean"): a stemmed "mean" matches a glossary's "meaning"
/// column in every header. They match nearly every passage, so with `OR`
/// they rank filler over the passage the question is about. Compared without
/// regard to case. English only: the documents the index holds today are
/// Thread Flow's own, which are English; another language's words pass
/// through untouched.
pub const FUNCTION_WORDS: [&str; 39] = [
    "what", "which", "who", "how", "why", "where", "when", "is", "are", "be", "do", "does", "can",
    "a", "an", "the", "i", "my", "me", "it", "this", "that", "to", "of", "in", "on", "for", "and",
    "or", "with", "from", "by", "at", "as", "about", "into", "mean", "means", "meaning",
];

/// Whether `word` is one of the [`FUNCTION_WORDS`].
fn is_function_word(word: &str) -> bool {
    FUNCTION_WORDS
        .iter()
        .any(|function| function.eq_ignore_ascii_case(word))
}

/// The FTS5 `MATCH` expression for `text`: its content words, each quoted,
/// joined with `OR`, at most [`WORDS_MOST`] of them; its function words only
/// when it has no other. `None` when `text` holds no word, so the caller asks
/// nothing rather than everything.
#[must_use]
pub fn match_expression(text: &str) -> Option<String> {
    let words = words(text);
    if words.is_empty() {
        return None;
    }
    let quoted: Vec<String> = words
        .iter()
        .map(|word| format!("\"{}\"", word.replace('"', "\"\"")))
        .collect();
    Some(quoted.join(" OR "))
}

/// The title a passage holds when it is exactly what `text` asks about: the
/// words [`match_expression`] searches for, in order, joined with one space,
/// ASCII letters in lower case (as SQLite's `lower` folds them). "what is a
/// card" gives `card`, a glossary row's title for that term (`KB-term-first`).
/// `None` when `text` holds no word.
#[must_use]
pub fn exact_title(text: &str) -> Option<String> {
    let words = words(text);
    (!words.is_empty()).then(|| words.join(" ").to_ascii_lowercase())
}

/// The words of `text` a search looks for: its content words, at most
/// [`WORDS_MOST`], each once, in order; its function words only when it has no
/// other.
fn words(text: &str) -> Vec<&str> {
    let mut content: Vec<&str> = Vec::new();
    let mut function: Vec<&str> = Vec::new();
    for word in text
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty() && !OPERATORS.contains(word))
    {
        if content.len() == WORDS_MOST {
            break;
        }
        let kept = if is_function_word(word) {
            &mut function
        } else {
            &mut content
        };
        if kept.len() < WORDS_MOST && !kept.contains(&word) {
            kept.push(word);
        }
    }
    if content.is_empty() {
        function
    } else {
        content
    }
}
