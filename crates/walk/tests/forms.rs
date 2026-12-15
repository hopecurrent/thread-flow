// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The forms and the `wanted` list (`WALK-forms`, `WALK-wanted`): each form
//! takes what has it and refuses what does not, by code. A path is checked
//! against a scratch folder of the test's own.

mod common;

use common::Scratch;
use rstest::rstest;
use serde_json::{Value, json};
use std::path::Path;
use thread_flow_walk::form::{Fact, Form, expanded, wanted};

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

/// A device, and its home: one weave's file, one note, and one folder.
fn device() -> Scratch {
    let device = Scratch::new("forms");
    device.file("tiny.stol.json", "{}");
    device.file("notes.txt", "");
    device.folder("work");
    device
}

#[rstest]
#[case::text(Form::Text, json!("Tiny"), json!("Tiny"))]
#[case::text_is_trimmed(Form::Text, json!("  Tiny weave \n"), json!("Tiny weave"))]
#[case::text_at_its_most(Form::Text, json!("x".repeat(200)), json!("x".repeat(200)))]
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
    let taken = form.take(&value, None);
    assert_eq!(taken, Ok(kept));
}

#[rstest]
#[case::file(file(), "HERE/tiny.stol.json", "HERE/tiny.stol.json")]
#[case::file_is_trimmed(file(), " HERE/tiny.stol.json ", "HERE/tiny.stol.json")]
#[case::file_of_any_ending(any_file(), "HERE/notes.txt", "HERE/notes.txt")]
#[case::file_under_the_home(file(), "~/tiny.stol.json", "HERE/tiny.stol.json")]
#[case::folder(Form::Folder, "HERE/work", "HERE/work")]
#[case::folder_under_the_home(Form::Folder, "~/work", "HERE/work")]
#[case::the_home_itself(Form::Folder, "~", "HERE")]
fn walk_forms_a_path_on_this_device_is_taken_with_its_home_written_out(
    #[case] form: Form,
    #[case] value: &str,
    #[case] kept: &str,
) {
    let device = device();
    let taken = form.take(&json!(device.here(value)), Some(device.root()));
    assert_eq!(taken, Ok(json!(device.here(kept))));
}

#[rstest]
#[case::empty_text(Form::Text, json!("   "))]
#[case::text_over_its_most(Form::Text, json!("x".repeat(201)))]
#[case::text_of_two_lines(Form::Text, json!("one\ntwo"))]
#[case::text_that_is_a_number(Form::Text, json!(7))]
#[case::a_path_that_is_not_absolute(file(), json!("here/tiny.stol.json"))]
#[case::a_path_with_another_ending(file(), json!("/here/tiny.json"))]
#[case::a_path_over_its_most(any_file(), json!(format!("/{}", "x".repeat(4096))))]
#[case::a_path_of_two_lines(any_file(), json!("/here/a\n/here/b"))]
#[case::a_path_that_is_a_number(file(), json!(1))]
#[case::a_path_under_a_home_nobody_named(file(), json!("~/tiny.stol.json"))]
#[case::a_folder_that_is_not_absolute(Form::Folder, json!("work"))]
#[case::a_folder_that_is_a_number(Form::Folder, json!(1))]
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
    let taken = form.take(&value, None);
    assert_eq!(taken, Err(format!("Give {}.", form.sentence())));
}

#[rstest]
#[case::no_such_file(file(), "HERE/missing.stol.json", "file")]
#[case::a_folder_where_a_file_is_wanted(any_file(), "HERE/work", "file")]
#[case::a_file_path_at_its_most(any_file(), &format!("/{}", "x".repeat(4095)), "file")]
#[case::no_such_folder(Form::Folder, "HERE/missing", "folder")]
#[case::a_file_where_a_folder_is_wanted(Form::Folder, "HERE/notes.txt", "folder")]
fn walk_forms_a_path_that_is_not_on_this_device_is_refused_and_says_so(
    #[case] form: Form,
    #[case] value: &str,
    #[case] what: &str,
) {
    let device = device();
    let taken = form.take(&json!(device.here(value)), Some(device.root()));
    assert_eq!(
        taken,
        Err(format!(
            "No {what} is at that path. Give {}.",
            form.sentence()
        ))
    );
}

/// `WALK-forms`: a leading `~` stands for the home, and nothing else does.
#[rstest]
#[case::the_home("~", Some("/people/a"), "/people/a")]
#[case::under_the_home("~/Desktop/x", Some("/people/a"), "/people/a/Desktop/x")]
#[case::a_home_that_ends_in_a_slash("~/x", Some("/people/a/"), "/people/a/x")]
#[case::another_persons_home("~b/x", Some("/people/a"), "~b/x")]
#[case::a_tilde_inside("/x/~/y", Some("/people/a"), "/x/~/y")]
#[case::no_home_known("~/x", None, "~/x")]
#[case::plain("/x", Some("/people/a"), "/x")]
fn walk_forms_a_leading_tilde_is_written_out_as_the_home(
    #[case] path: &str,
    #[case] home: Option<&str>,
    #[case] written: &str,
) {
    assert_eq!(expanded(path, home.map(Path::new)), written);
}

#[rstest]
#[case::text(Form::Text, "one line of text, at most 200 bytes", false)]
#[case::file(
    file(),
    "a file on this device ending in .stol.json, by its full path or by where it is",
    true
)]
#[case::any_file(
    any_file(),
    "a file on this device, by its full path or by where it is",
    true
)]
#[case::folder(
    Form::Folder,
    "a folder on this device, by its full path or by where it is",
    true
)]
#[case::one_of(one_of(), "exactly one of: Red, green", false)]
#[case::port(Form::Port, "a port: a whole number from 1 to 65535", false)]
fn walk_forms_each_form_has_one_sentence_and_says_whether_its_value_is_a_path(
    #[case] form: Form,
    #[case] sentence: &str,
    #[case] path: bool,
) {
    assert_eq!((form.sentence().as_str(), form.path()), (sentence, path));
}

#[test]
fn walk_wanted_a_list_reads_as_its_facts_in_order() {
    let list = json!([
        {"name": "file", "question": "Which file?", "form": "file", "suffix": ".stol.json"},
        {"name": "where", "question": "Any file?", "form": "file"},
        {"name": "name", "question": "What name?", "form": "text"},
        {"name": "colour", "question": "Which colour?", "form": "one-of", "choices": ["Red", "green"]},
        {"name": "port", "question": "Which port?", "form": "port"},
        {"name": "path", "question": "Which folder?", "form": "folder"},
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
            fact("path", "Which folder?", Form::Folder),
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
#[case::no_form(json!([{"name": "a", "question": "Q?"}]), "`wanted[0]`: `form` is one of text, file, folder, one-of, and port")]
#[case::another_form(json!([{"name": "a", "question": "Q?", "form": "date"}]), "`wanted[0]`: `form` is one of text, file, folder, one-of, and port")]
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
