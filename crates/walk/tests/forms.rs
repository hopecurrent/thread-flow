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

use common::walked::fact;
use common::{Scratch, joined, tilde};
use rstest::rstest;
use serde_json::{Value, json};
use std::path::Path;
use thread_flow_walk::form::{Fact, Form, confirm, expanded, shown, wanted};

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
    assert_eq!(taken, Err(format!("That is not {}.", form.sentence())));
}

#[rstest]
#[case::no_such_file(file(), "HERE/missing.stol.json", "file")]
#[case::a_folder_where_a_file_is_wanted(any_file(), "HERE/work", "file")]
#[case::no_such_folder(Form::Folder, "HERE/missing", "folder")]
#[case::a_file_where_a_folder_is_wanted(Form::Folder, "HERE/notes.txt", "folder")]
fn walk_forms_a_path_that_is_not_on_this_device_is_refused_and_says_so(
    #[case] form: Form,
    #[case] value: &str,
    #[case] what: &str,
) {
    let device = device();
    let taken = form.take(&json!(device.here(value)), Some(device.root()));
    assert_eq!(taken, Err(format!("No {what} is at that path.")));
}

/// `WALK-forms`: a path of 4,096 bytes, the most a path may be, is a path,
/// and one that is not there is refused as not there. The path is under
/// the device's folder, so it is absolute on every system.
#[test]
fn walk_forms_a_file_path_at_its_most_that_is_not_there_is_refused_and_says_so() {
    let device = device();
    let root = device.root().to_string_lossy().len();
    let path = joined(device.root(), &"x".repeat(4096 - root - 1));

    let taken = any_file().take(&json!(path.to_string_lossy()), Some(device.root()));

    assert_eq!(
        (path.to_string_lossy().len(), taken),
        (4096, Err(String::from("No file is at that path.")))
    );
}

/// `WALK-forms`: a leading `~` stands for the home, and nothing else does.
#[rstest]
#[case::the_home("~", Some("/people/a"), "/people/a")]
#[case::under_the_home("~/Desktop/x", Some("/people/a"), &joined(Path::new("/people/a"), "Desktop/x").display().to_string())]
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

/// `WALK-forms`: on a system whose separator is `\`, a leading `~\`
/// stands for the home as `~/` does; elsewhere `\` is part of a name, and
/// `~\Desktop\x` is one name, not under the home.
#[test]
fn walk_forms_a_tilde_and_this_systems_separator_is_written_out_as_the_home() {
    let under = joined(Path::new("/people/a"), "Desktop/x")
        .display()
        .to_string();
    let as_written = [String::from(r"~\Desktop\x"), under];
    let this = usize::from(std::path::MAIN_SEPARATOR == '\\');

    let written = expanded(r"~\Desktop\x", Some(Path::new("/people/a")));

    assert_eq!(written, as_written[this]);
}

#[rstest]
#[case::text(Form::Text, "one line of text, at most 200 bytes", false)]
#[case::file(file(), "a file on this device ending in .stol.json", true)]
#[case::any_file(any_file(), "a file on this device", true)]
#[case::folder(Form::Folder, "a folder on this device", true)]
#[case::one_of(one_of(), "exactly one of the choices", false)]
#[case::port(Form::Port, "a whole number from 1 to 65535", false)]
fn walk_forms_each_form_has_one_sentence_and_says_whether_its_value_is_a_path(
    #[case] form: Form,
    #[case] sentence: &str,
    #[case] path: bool,
) {
    assert_eq!((form.sentence().as_str(), form.path()), (sentence, path));
}

/// `WALK-forms`: a path under the home is shown as the person says it.
#[rstest]
#[case::the_home("/people/a", Some("/people/a"), "~")]
#[case::under_the_home("/people/a/x/y", Some("/people/a"), &tilde("x/y"))]
#[case::beside_the_home("/people/ab/x", Some("/people/a"), "/people/ab/x")]
#[case::no_home_known("/people/a/x", None, "/people/a/x")]
#[case::no_path("Tiny", Some("/people/a"), "Tiny")]
fn walk_forms_a_path_under_the_home_is_shown_with_a_tilde(
    #[case] path: &str,
    #[case] home: Option<&str>,
    #[case] as_shown: &str,
) {
    assert_eq!(shown(path, home.map(Path::new)), as_shown);
}

#[test]
fn walk_wanted_a_list_reads_as_its_facts_in_order() {
    let list = json!([
        {"name": "file", "question": "Which file?", "description": "The file.", "example": "~/a.stol.json", "form": "file", "suffix": ".stol.json"},
        {"name": "note", "question": "Any note on {file}?", "description": "A note.", "example": "Red", "form": "file", "optional": true},
    ]);
    assert_eq!(
        wanted(&list),
        Ok(vec![
            Fact {
                name: String::from("file"),
                question: String::from("Which file?"),
                description: String::from("The file."),
                example: String::from("~/a.stol.json"),
                form: file(),
                optional: false,
            },
            Fact {
                name: String::from("note"),
                question: String::from("Any note on {file}?"),
                description: String::from("A note."),
                example: String::from("Red"),
                form: any_file(),
                optional: true,
            },
        ])
    );
}

/// A list of one `text` named `a`, with `more` laid over it.
fn one(more: &Value) -> Value {
    json!([fact("a", "text", more)])
}

/// A list of `count` facts, each well formed.
fn facts(count: usize) -> Value {
    Value::Array(
        (0..count)
            .map(|at| fact(&format!("f{at}"), "text", &json!({})))
            .collect(),
    )
}

#[rstest]
#[case::not_a_list(json!({"name": "a"}), "`wanted` is a list of 1 to 20 facts")]
#[case::an_empty_list(json!([]), "`wanted` is a list of 1 to 20 facts")]
#[case::too_many_facts(facts(21), "`wanted` is a list of 1 to 20 facts")]
#[case::no_name(one(&json!({"name": null})), "`wanted[0]`: `name` is 1 to 64 bytes on one line")]
#[case::an_empty_name(one(&json!({"name": ""})), "`wanted[0]`: `name` is 1 to 64 bytes on one line")]
#[case::a_long_name(one(&json!({"name": "n".repeat(65)})), "`wanted[0]`: `name` is 1 to 64 bytes on one line")]
#[case::a_name_of_two_lines(one(&json!({"name": "a\nb"})), "`wanted[0]`: `name` is 1 to 64 bytes on one line")]
#[case::a_name_twice(json!([fact("a", "text", &json!({})), fact("a", "text", &json!({}))]), "`wanted[1]`: the name a is given twice")]
#[case::no_question(one(&json!({"question": null})), "`wanted[0]`: `question` is 1 to 300 bytes on one line")]
#[case::a_long_question(one(&json!({"question": "q".repeat(301)})), "`wanted[0]`: `question` is 1 to 300 bytes on one line")]
#[case::no_description(one(&json!({"description": null})), "`wanted[0]`: `description` is 1 to 200 bytes on one line")]
#[case::a_long_description(one(&json!({"description": "d".repeat(201)})), "`wanted[0]`: `description` is 1 to 200 bytes on one line")]
#[case::no_example(one(&json!({"example": ""})), "`wanted[0]`: `example` is 1 to 100 bytes on one line")]
#[case::a_long_example(one(&json!({"example": "e".repeat(101)})), "`wanted[0]`: `example` is 1 to 100 bytes on one line")]
#[case::a_question_with_an_open_brace(one(&json!({"question": "What {a?"})), "`wanted[0]`: a `{` has no `}` after it")]
#[case::a_question_that_shows_no_earlier_fact(one(&json!({"question": "What {a}?"})), "`wanted[0]`: `question` names {a}, which is no earlier fact that is always given")]
#[case::a_question_that_shows_an_optional_fact(json!([fact("b", "text", &json!({"optional": true})), fact("a", "text", &json!({"question": "What of {b}?"}))]), "`wanted[1]`: `question` names {b}, which is no earlier fact that is always given")]
#[case::an_optional_that_is_no_boolean(one(&json!({"optional": "yes"})), "`wanted[0]`: `optional` is true or false")]
#[case::no_form(one(&json!({"form": null})), "`wanted[0]`: `form` is one of text, file, folder, one-of, and port")]
#[case::another_form(one(&json!({"form": "date"})), "`wanted[0]`: `form` is one of text, file, folder, one-of, and port")]
#[case::a_suffix_that_is_no_text(one(&json!({"form": "file", "suffix": 1})), "`wanted[0]`: a suffix is 1 to 32 bytes on one line")]
#[case::an_empty_suffix(one(&json!({"form": "file", "suffix": ""})), "`wanted[0]`: a suffix is 1 to 32 bytes on one line")]
#[case::a_long_suffix(one(&json!({"form": "file", "suffix": "s".repeat(33)})), "`wanted[0]`: a suffix is 1 to 32 bytes on one line")]
#[case::no_choices(one(&json!({"form": "one-of"})), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
#[case::empty_choices(one(&json!({"form": "one-of", "choices": []})), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
#[case::a_choice_that_is_no_text(one(&json!({"form": "one-of", "choices": ["x", 1]})), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
#[case::a_long_choice(one(&json!({"form": "one-of", "choices": ["c".repeat(101)]})), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
#[case::too_many_choices(one(&json!({"form": "one-of", "choices": vec!["c"; 21]})), "`wanted[0]`: `choices` is 1 to 20 texts, each 1 to 100 bytes on one line")]
fn walk_wanted_a_list_that_is_not_one_is_refused_by_its_place(
    #[case] list: Value,
    #[case] why: &str,
) {
    assert_eq!(wanted(&list), Err(why.to_owned()));
}

#[rstest]
#[case::facts(facts(20), 20)]
#[case::a_name(one(&json!({"name": "n".repeat(64)})), 1)]
#[case::a_question(one(&json!({"question": "q".repeat(300)})), 1)]
#[case::a_description(one(&json!({"description": "d".repeat(200)})), 1)]
#[case::an_example(one(&json!({"example": "e".repeat(100)})), 1)]
#[case::a_suffix(one(&json!({"form": "file", "suffix": "s".repeat(32)})), 1)]
#[case::choices(one(&json!({"form": "one-of", "choices": vec!["c".repeat(100); 20]})), 1)]
fn walk_wanted_a_list_at_its_largest_sizes_is_read(#[case] list: Value, #[case] count: usize) {
    assert_eq!(wanted(&list).map(|facts| facts.len()), Ok(count));
}

/// One fact that takes exactly `bytes` to tell the model beside another that
/// takes 2,181: its example is as long as is left.
fn facts_of(bytes: usize) -> Value {
    let choices = |count: usize| json!({"form": "one-of", "choices": vec!["c".repeat(100); count]});
    let list = |example: usize| {
        let mut last = fact("b", "one-of", &choices(16));
        last["example"] = json!("e".repeat(example));
        json!([fact("a", "one-of", &choices(20)), last])
    };
    let told: usize = wanted(&list(1))
        .expect("the facts read")
        .iter()
        .map(|fact| thread_flow_walk::read::told(fact).len())
        .sum();
    list(1 + bytes - told)
}

/// `WALK-wanted`: what a job's facts take to tell the model is capped.
#[rstest]
#[case::at_the_cap(4000, Ok(2))]
#[case::over_the_cap(
    4001,
    Err(String::from("`wanted` takes more than 4000 bytes to tell the model"))
)]
fn walk_wanted_facts_over_the_bytes_of_one_message_are_refused(
    #[case] bytes: usize,
    #[case] read: Result<usize, String>,
) {
    assert_eq!(wanted(&facts_of(bytes)).map(|facts| facts.len()), read);
}

/// `WALK-secrets`: named, asked for, or described as a secret.
#[rstest]
#[case::by_its_name(json!({"name": "api_key"}), "key")]
#[case::by_its_name_in_one_word(json!({"name": "ApiKey"}), "apikey")]
#[case::by_its_question(json!({"question": "What is the PASSWORD?"}), "password")]
#[case::by_its_description(json!({"description": "The host's access-token."}), "token")]
#[case::in_the_plural(json!({"description": "Any secrets it needs."}), "secrets")]
fn walk_secrets_a_fact_that_asks_for_a_secret_is_refused(#[case] more: Value, #[case] word: &str) {
    let refused = wanted(&one(&more)).expect_err("refused");
    assert!(
        refused.ends_with(&format!(
            "asks for a secret (`{word}`): a secret is never asked for through a model (design/policies/models.md, Asking 7)"
        )),
        "{refused}"
    );
}

#[rstest]
#[case::a_keyboard(json!({"question": "Which keyboard?"}))]
#[case::a_secretary(json!({"description": "The secretary of the board."}))]
fn walk_secrets_a_word_that_only_holds_one_is_not_refused(#[case] more: Value) {
    assert!(wanted(&one(&more)).is_ok());
}

/// `WALK-confirm`: a job's `confirm` shows every fact, and nothing else.
#[rstest]
#[case::every_fact(json!("Send {a} to {b}?"), Ok(String::from("Send {a} to {b}?")))]
#[case::no_text(json!(true), Err(String::from("`confirm` is 1 to 300 bytes on one line")))]
#[case::too_long(json!("c".repeat(301)), Err(String::from("`confirm` is 1 to 300 bytes on one line")))]
#[case::a_fact_not_shown(json!("Send {a}?"), Err(String::from("`confirm` does not show {b}")))]
#[case::a_name_that_is_no_fact(json!("Send {a} to {b} and {c}?"), Err(String::from("`confirm` names {c}, which is no fact")))]
#[case::an_open_brace(json!("Send {a} to {b?"), Err(String::from("a `{` has no `}` after it")))]
fn walk_confirm_the_question_shows_every_fact(
    #[case] held: Value,
    #[case] read: Result<String, String>,
) {
    let facts = wanted(&json!([
        fact("a", "text", &json!({})),
        fact("b", "text", &json!({}))
    ]))
    .expect("the facts read");
    assert_eq!(confirm(&held, &facts), read);
}
