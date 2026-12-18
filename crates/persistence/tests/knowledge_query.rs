// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A knowledge query made safe (`src/knowledge_query.rs`): whatever the
//! text, the expression is quoted words joined with `OR`, and FTS5 runs it.

use rusqlite::Connection;
use thread_flow_persistence::knowledge_query::{FUNCTION_WORDS, WORDS_MOST, match_expression};

/// The words of `expression`, when it has the one shape the function
/// promises: `"w" OR "w" OR ...`, each word alphanumeric and not empty.
/// Panics on any other shape.
fn words_of(expression: &str) -> Vec<String> {
    expression
        .split(" OR ")
        .map(|part| {
            let word = part
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or_else(|| panic!("{part:?} in {expression:?} is not one quoted word"));
            assert!(
                !word.is_empty() && word.chars().all(char::is_alphanumeric),
                "{word:?} in {expression:?} is not one word"
            );
            word.to_owned()
        })
        .collect()
}

/// Texts a person or a model might send, chosen to break a naive query.
const NASTY: &[&str] = &[
    "\"",
    "\"\"\"",
    "a\"b",
    "\"unclosed phrase",
    "foo*",
    "*",
    "title:secret",
    "^start",
    "-excluded",
    "+plus",
    "(group",
    "group)",
    "((()))",
    "{col1 col2}: word",
    "a AND b",
    "a OR b",
    "NOT a",
    "NEAR(a b, 3)",
    "AND",
    "OR OR OR",
    "a NEAR/2 b",
    "col:\"x\" AND (y OR -z*) NOT ^w",
    "'; DROP TABLE passages; --",
    "\\ \\\" \\\\",
    "rocket 🚀 launch",
    "🚀🔥👍",
    "東京の天気",
    "東京 天気 予報",
    "Ünïcödé façade naïve",
    "e\u{301}",
    "\u{200b}zero\u{200b}width",
    "null\0byte",
    "tab\tnew\nline\r\n",
    "",
    "   \t\n  ",
];

#[test]
fn nasty_text_gives_only_quoted_words_joined_by_or() {
    for text in NASTY {
        if let Some(expression) = match_expression(text) {
            words_of(&expression);
        }
    }
}

#[test]
fn quotes_and_operators_do_not_change_the_structure() {
    let expression =
        match_expression("col:\"x\" AND (y OR -z*) NOT ^w NEAR(v)").expect("there are words");
    assert_eq!(words_of(&expression), ["col", "x", "y", "z", "w", "v"]);
    assert_eq!(
        match_expression("say \"hi OR bye\""),
        Some("\"say\" OR \"hi\" OR \"bye\"".to_owned())
    );
}

#[test]
fn bare_operators_are_dropped_but_words_holding_them_are_not() {
    assert_eq!(match_expression("AND OR NOT NEAR"), None);
    assert_eq!(
        match_expression("ANDROID ORDER NOTE NEARBY and or"),
        Some("\"ANDROID\" OR \"ORDER\" OR \"NOTE\" OR \"NEARBY\"".to_owned())
    );
    assert_eq!(
        match_expression("and or"),
        Some("\"and\" OR \"or\"".to_owned())
    );
}

#[test]
fn a_question_is_asked_by_its_content_words() {
    for (question, words) in [
        ("what is a card", &["card"][..]),
        ("what is a weave", &["weave"]),
        ("How do I share a weave?", &["share", "weave"]),
        ("how do I add a mail account", &["add", "mail", "account"]),
        ("What does THE card maker do", &["card", "maker"]),
        ("what does rests mean", &["rests"]),
        ("what is the meaning of a card", &["card"]),
    ] {
        let expression = match_expression(question).expect("there are words");
        assert_eq!(words_of(&expression), words, "{question:?}");
    }
}

#[test]
fn a_question_of_only_function_words_keeps_them_all() {
    assert_eq!(
        match_expression("What is it?"),
        Some("\"What\" OR \"is\" OR \"it\"".to_owned())
    );
    let all = FUNCTION_WORDS.join(" ");
    let expression = match_expression(&all).expect("there are words");
    assert_eq!(
        words_of(&expression).len(),
        FUNCTION_WORDS.len().min(WORDS_MOST)
    );
}

#[test]
fn other_languages_and_emoji_pass_the_function_words_untouched() {
    assert_eq!(
        match_expression("東京 の 天気"),
        Some("\"東京\" OR \"の\" OR \"天気\"".to_owned())
    );
    assert_eq!(
        match_expression("qué es una tarjeta"),
        Some("\"qué\" OR \"es\" OR \"una\" OR \"tarjeta\"".to_owned())
    );
    assert_eq!(
        match_expression("what is a 🚀 rocket"),
        Some("\"rocket\"".to_owned())
    );
}

#[test]
fn function_words_do_not_count_against_the_cap() {
    let fillers = "the a of to in ".repeat(100);
    let text: String = format!(
        "{fillers}{}",
        (0..40).map(|n| format!("w{n} ")).collect::<String>()
    );
    let words = words_of(&match_expression(&text).expect("there are words"));
    assert_eq!(words.len(), WORDS_MOST);
    assert_eq!(words.first().map(String::as_str), Some("w0"));
}

#[test]
fn empty_and_whitespace_only_text_has_no_expression() {
    for text in ["", " ", "\t\n\r", "\u{3000}", "\"\"", "*:^-()", "🚀🔥"] {
        assert_eq!(match_expression(text), None, "{text:?}");
    }
}

#[test]
fn emoji_separate_words_and_cjk_is_kept() {
    assert_eq!(
        match_expression("rocket🚀launch"),
        Some("\"rocket\" OR \"launch\"".to_owned())
    );
    assert_eq!(
        match_expression("東京 天気"),
        Some("\"東京\" OR \"天気\"".to_owned())
    );
    assert_eq!(match_expression("Ünïcödé"), Some("\"Ünïcödé\"".to_owned()));
}

#[test]
fn a_repeated_word_is_kept_once() {
    assert_eq!(
        match_expression("cat dog cat cat"),
        Some("\"cat\" OR \"dog\"".to_owned())
    );
}

#[test]
fn very_long_text_keeps_at_most_the_cap() {
    let text: String = (0..10_000).map(|n| format!("w{n} \"*( ")).collect();
    let expression = match_expression(&text).expect("there are words");
    let words = words_of(&expression);
    assert_eq!(words.len(), WORDS_MOST);
    assert_eq!(words.first().map(String::as_str), Some("w0"));

    let one_word = "x".repeat(100_000);
    assert_eq!(match_expression(&one_word), Some(format!("\"{one_word}\"")));
}

/// Every nasty text, and every pair of them, runs against a real FTS5 table
/// without an error; and a passage holding more of the words ranks first.
#[test]
fn fts5_runs_every_expression() {
    let connection = Connection::open_in_memory().expect("an in-memory database");
    connection
        .execute_batch(
            "CREATE VIRTUAL TABLE passages USING fts5(body);
             INSERT INTO passages(body) VALUES
               ('the rocket launch was delayed'),
               ('rocket fuel'),
               ('東京 の 天気 は 晴れ');",
        )
        .expect("FTS5 is in the bundled SQLite");
    let mut statement = connection
        .prepare("SELECT body FROM passages WHERE passages MATCH ?1 ORDER BY rank")
        .expect("the query prepares");

    let mut texts: Vec<String> = NASTY.iter().map(|text| (*text).to_owned()).collect();
    for left in NASTY {
        for right in NASTY {
            texts.push(format!("{left}{right}"));
        }
    }
    texts.push((0..5_000).map(|n| format!("w{n} OR ")).collect());
    for text in &texts {
        if let Some(expression) = match_expression(text) {
            let rows: rusqlite::Result<Vec<String>> = statement
                .query_map([&expression], |row| row.get(0))
                .and_then(Iterator::collect);
            rows.unwrap_or_else(|error| panic!("{text:?} as {expression:?}: {error}"));
        }
    }

    let expression = match_expression("rocket launch?").expect("there are words");
    let ranked: Vec<String> = statement
        .query_map([&expression], |row| row.get(0))
        .and_then(Iterator::collect)
        .expect("the query runs");
    assert_eq!(ranked, ["the rocket launch was delayed", "rocket fuel"]);
}
