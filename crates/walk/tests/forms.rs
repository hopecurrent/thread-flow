// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The forms and the `wanted` list (`WALK-forms`, `WALK-wanted`): each form
//! takes what has it and refuses what does not, by code.

use rstest::rstest;
use serde_json::{Value, json};
use thread_flow_walk::form::{Fact, Form, wanted};

/// A device whose only files are under `/here/`.
fn is_file(path: &str) -> bool {
    path.starts_with("/here/")
}

fn file() -> Form {
    Form::File {
        suffix: String::from(".stol.json"),
    }
}

fn any_file() -> Form {
    Form::File {
        suffix: String::new(),
    }
}

fn one_of() -> Form {
    Form::OneOf {
        choices: vec![String::from("Red"), String::from("green")],
    }
}

#[rstest]
#[case::text(Form::Text, json!("Tiny"), json!("Tiny"))]
#[case::text_is_trimmed(Form::Text, json!("  Tiny weave \n"), json!("Tiny weave"))]
#[case::text_at_its_most(Form::Text, json!("x".repeat(200)), json!("x".repeat(200)))]
#[case::file(file(), json!("/here/tiny.stol.json"), json!("/here/tiny.stol.json"))]
#[case::file_is_trimmed(file(), json!(" /here/tiny.stol.json "), json!("/here/tiny.stol.json"))]
#[case::file_of_any_ending(any_file(), json!("/here/notes.txt"), json!("/here/notes.txt"))]
#[case::one_of(one_of(), json!("green"), json!("green"))]
#[case::one_of_in_another_case(one_of(), json!(" red "), json!("Red"))]
#[case::port_as_text(Form::Port, json!(" 8080 "), json!(8080))]
#[case::port_as_a_number(Form::Port, json!(8080), json!(8080))]
#[case::the_lowest_port(Form::Port, json!("1"), json!(1))]
#[case::the_highest_port(Form::Port, json!(65535), json!(65535))]
fn walk_forms_a_value_with_the_form_is_taken_as_it_is_kept(
    #[case] form: Form,
    #[case] value: Value,
    #[case] kept: Value,
) {
    let taken = form.take(&value, &is_file);
    assert_eq!(taken, Ok(kept));
}

#[rstest]
#[case::empty_text(Form::Text, json!("   "))]
#[case::text_over_its_most(Form::Text, json!("x".repeat(201)))]
#[case::text_of_two_lines(Form::Text, json!("one\ntwo"))]
#[case::text_that_is_a_number(Form::Text, json!(7))]
#[case::a_path_that_is_not_absolute(file(), json!("here/tiny.stol.json"))]
#[case::a_path_with_another_ending(file(), json!("/here/tiny.json"))]
#[case::a_path_over_its_most(any_file(), json!(format!("/here/{}", "x".repeat(4096))))]
#[case::a_path_of_two_lines(any_file(), json!("/here/a\n/here/b"))]
#[case::a_path_that_is_a_number(file(), json!(1))]
#[case::a_choice_not_listed(one_of(), json!("blue"))]
#[case::a_choice_that_is_a_number(one_of(), json!(1))]
#[case::port_zero(Form::Port, json!("0"))]
#[case::a_port_too_high(Form::Port, json!(65536))]
#[case::a_port_in_words(Form::Port, json!("eighty"))]
#[case::a_port_with_a_fraction(Form::Port, json!(80.5))]
#[case::a_port_that_is_a_list(Form::Port, json!([80]))]
fn walk_forms_a_value_without_the_form_is_refused_with_the_form_in_one_sentence(
    #[case] form: Form,
    #[case] value: Value,
) {
    let taken = form.take(&value, &is_file);
    assert_eq!(taken, Err(format!("Give {}.", form.sentence())));
}

#[test]
fn walk_forms_a_path_that_is_no_file_on_this_device_is_refused() {
    let taken = file().take(&json!("/nowhere/tiny.stol.json"), &is_file);
    assert_eq!(
        taken,
        Err(String::from(
            "No file is at that path. Give the full path of a file on this device, starting with / and ending in .stol.json."
        ))
    );
}

#[rstest]
#[case::text(Form::Text, "one line of text, at most 200 bytes", true)]
#[case::file(
    file(),
    "the full path of a file on this device, starting with / and ending in .stol.json",
    true
)]
#[case::any_file(
    any_file(),
    "the full path of a file on this device, starting with /",
    true
)]
#[case::one_of(one_of(), "exactly one of: Red, green", false)]
#[case::port(Form::Port, "a port: a whole number from 1 to 65535", false)]
fn walk_forms_each_form_has_one_sentence_and_says_whether_its_value_is_copied(
    #[case] form: Form,
    #[case] sentence: &str,
    #[case] copied: bool,
) {
    assert_eq!(
        (form.sentence().as_str(), form.copied()),
        (sentence, copied)
    );
}

#[test]
fn walk_wanted_a_list_reads_as_its_facts_in_order() {
    let list = json!([
        {"name": "file", "question": "Which file?", "form": "file", "suffix": ".stol.json"},
        {"name": "where", "question": "Any file?", "form": "file"},
        {"name": "name", "question": "What name?", "form": "text"},
        {"name": "colour", "question": "Which colour?", "form": "one-of", "choices": ["Red", "green"]},
        {"name": "port", "question": "Which port?", "form": "port"},
    ]);
    let fact = |name: &str, question: &str, form: Form| Fact {
        name: name.to_owned(),
        question: question.to_owned(),
        form,
    };
    assert_eq!(
        wanted(&list),
        Ok(vec![
            fact("file", "Which file?", file()),
            fact("where", "Any file?", any_file()),
            fact("name", "What name?", Form::Text),
            fact("colour", "Which colour?", one_of()),
            fact("port", "Which port?", Form::Port),
        ])
    );
}

/// A list of `count` facts, each well formed.
fn facts(count: usize) -> Value {
    Value::Array(
        (0..count)
            .map(|at| json!({"name": format!("f{at}"), "question": "Q?", "form": "text"}))
            .collect(),
    )
}

#[rstest]
#[case::not_a_list(json!({"name": "a"}), "`wanted` is a list of 1 to 20 facts")]
#[case::an_empty_list(json!([]), "`wanted` is a list of 1 to 20 facts")]
#[case::too_many_facts(facts(21), "`wanted` is a list of 1 to 20 facts")]
#[case::no_name(json!([{"question": "Q?", "form": "text"}]), "`wanted[0]`: `name` is 1 to 64 bytes on one line")]
#[case::an_empty_name(json!([{"name": "", "question": "Q?", "form": "text"}]), "`wanted[0]`: `name` is 1 to 64 bytes on one line")]
#[case::a_long_name(json!([{"name": "n".repeat(65), "question": "Q?", "form": "text"}]), "`wanted[0]`: `name` is 1 to 64 bytes on one line")]
#[case::a_name_of_two_lines(json!([{"name": "a\nb", "question": "Q?", "form": "text"}]), "`wanted[0]`: `name` is 1 to 64 bytes on one line")]
#[case::a_name_twice(json!([{"name": "a", "question": "Q?", "form": "text"}, {"name": "a", "question": "Q?", "form": "text"}]), "`wanted[1]`: the name a is given twice")]
#[case::no_question(json!([{"name": "a", "form": "text"}]), "`wanted[0]`: `question` is 1 to 300 bytes on one line")]
#[case::a_long_question(json!([{"name": "a", "question": "q".repeat(301), "form": "text"}]), "`wanted[0]`: `question` is 1 to 300 bytes on one line")]
#[case::no_form(json!([{"name": "a", "question": "Q?"}]), "`wanted[0]`: `form` is one of text, file, one-of, and port")]
#[case::another_form(json!([{"name": "a", "question": "Q?", "form": "date"}]), "`wanted[0]`: `form` is one of text, file, one-of, and port")]
#[case::a_suffix_that_is_no_text(json!([{"name": "a", "question": "Q?", "form": "file", "suffix": 1}]), "`wanted[0]`: a suffix is 1 to 32 bytes on one line")]
#[case::an_empty_suffix(json!([{"name": "a", "question": "Q?", "form": "file", "suffix": ""}]), "`wanted[0]`: a suffix is 1 to 32 bytes on one line")]
#[case::a_long_suffix(json!([{"name": "a", "question": "Q?", "form": "file", "suffix": "s".repeat(33)}]), "`wanted[0]`: a suffix is 1 to 32 bytes on one line")]
#[case::no_choices(json!([{"name": "a", "question": "Q?", "form": "one-of"}]), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
#[case::empty_choices(json!([{"name": "a", "question": "Q?", "form": "one-of", "choices": []}]), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
#[case::a_choice_that_is_no_text(json!([{"name": "a", "question": "Q?", "form": "one-of", "choices": ["x", 1]}]), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
#[case::a_long_choice(json!([{"name": "a", "question": "Q?", "form": "one-of", "choices": ["c".repeat(101)]}]), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
#[case::too_many_choices(json!([{"name": "a", "question": "Q?", "form": "one-of", "choices": vec!["c"; 21]}]), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
fn walk_wanted_a_list_that_is_not_one_is_refused_by_its_place(
    #[case] list: Value,
    #[case] why: &str,
) {
    assert_eq!(wanted(&list), Err(why.to_owned()));
}

#[rstest]
#[case::facts(facts(20), 20)]
#[case::a_name(json!([{"name": "n".repeat(64), "question": "Q?", "form": "text"}]), 1)]
#[case::a_question(json!([{"name": "a", "question": "q".repeat(300), "form": "text"}]), 1)]
#[case::a_suffix(json!([{"name": "a", "question": "Q?", "form": "file", "suffix": "s".repeat(32)}]), 1)]
#[case::choices(json!([{"name": "a", "question": "Q?", "form": "one-of", "choices": vec!["c".repeat(100); 20]}]), 1)]
fn walk_wanted_a_list_at_its_largest_sizes_is_read(#[case] list: Value, #[case] count: usize) {
    assert_eq!(wanted(&list).map(|facts| facts.len()), Ok(count));
}
