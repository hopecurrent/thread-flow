// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! How the person is asked: the question with the values in it
//! (`WALK-questions`), the reprompt after a miss (`WALK-reprompt`,
//! `WALK-misses`), leaving out and stopping (`WALK-skip`, `WALK-stop`), and
//! the outright question before a job that is hard to undo (`WALK-confirm`).

mod common;

use common::tilde;
use common::walked::{Given, Q_FILE, Ran, Talk, WHICH, fact, home, kept_jobs, q_name, wanted};
use rstest::rstest;
use serde_json::{Value, json};
use std::path::Path;
use thread_flow_walk::ask::{Miss, Reprompt, filled, listed, named, outright, value, which};
use thread_flow_walk::find::{Found, Places};
use thread_flow_walk::form;

/// `WALK-questions`.
#[rstest]
#[case::no_name("Which?", "Which?")]
#[case::one_name("Call {file} what?", &format!("Call {} what?", tilde("a.txt")))]
#[case::two_names("{port} for {file}", &format!("8080 for {}", tilde("a.txt")))]
#[case::a_value_with_braces("Is {odd} it?", "Is {file} it?")]
#[case::a_name_with_no_value("Is {note} it?", "Is nothing it?")]
fn walk_questions_a_name_in_braces_is_its_value(#[case] text: &str, #[case] asked: &str) {
    let have = json!({"file": "/people/a/a.txt", "port": 8080, "odd": "{file}"});
    let have = have.as_object().expect("an object");
    assert_eq!(filled(text, have, Some(Path::new("/people/a"))), asked);
}

#[rstest]
#[case::none("Which?", Ok(vec![]))]
#[case::two("{a} or {b}?", Ok(vec!["a", "b"]))]
#[case::open("{a} or {b", Err(String::from("a `{` has no `}` after it")))]
fn walk_questions_the_names_a_text_holds(
    #[case] text: &str,
    #[case] names: Result<Vec<&str>, String>,
) {
    assert_eq!(named(text), names);
}

#[rstest]
#[case::none(&[], "")]
#[case::one(&["a"], "a")]
#[case::two(&["a", "b"], "a or b")]
#[case::three(&["a", "b", "c"], "a, b or c")]
fn walk_questions_choices_are_listed_as_a_person_says_them(
    #[case] words: &[&str],
    #[case] said: &str,
) {
    let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    assert_eq!(listed(&words, "or"), said);
}

#[test]
fn walk_questions_a_value_that_is_no_text_is_shown_as_it_is() {
    assert_eq!(value(&json!(8080), None), "8080");
}

/// The words after a miss for the fact `held`, with the paths found at the
/// place `looked` names.
fn words(
    held: &Value,
    looked: Option<(&str, &[&str], bool)>,
    with_home: bool,
    miss: Miss,
) -> String {
    let home = Path::new("/people/a");
    let places = Places {
        home: with_home.then(|| home.to_path_buf()),
        folders: Vec::new(),
    };
    let offered = places.offered();
    let found = looked.map(|(place, paths, more)| {
        let found = Found {
            paths: paths.iter().map(|path| (*path).to_owned()).collect(),
            more,
        };
        (places.named(place).expect("the place"), found)
    });
    Reprompt {
        fact: &form::wanted(&json!([held])).expect("the fact reads")[0],
        looked: found.as_ref().map(|(place, found)| (place, found)),
        places: &offered,
        home: with_home.then_some(home),
    }
    .text(miss)
}

/// `WALK-reprompt`: what exists, what is missing, and how to give it, each
/// time with more.
#[rstest]
#[case::a_text(fact("name", "text", &json!({})), Miss::First, "I still need the name, for example Red.")]
#[case::a_text_again(fact("name", "text", &json!({})), Miss::Again, "The name of it. I still need the name, for example Red. You can also change an earlier answer, or stop.")]
#[case::a_text_the_last_time(fact("name", "text", &json!({})), Miss::Last, "I will not ask for the name again. It is one line of text, at most 200 bytes, such as Red. Give the name now, or say stop and nothing is done.")]
#[case::a_choice(fact("colour", "one-of", &json!({"choices": ["Red", "green", "blue"]})), Miss::First, "Which colour is it: Red, green or blue?")]
#[case::a_choice_the_last_time(fact("colour", "one-of", &json!({"choices": ["Red", "green"]})), Miss::Last, "I will not ask for the colour again. The choices are Red and green. Give the colour now, or say stop and nothing is done.")]
fn walk_reprompt_each_miss_is_asked_with_more_help(
    #[case] held: Value,
    #[case] miss: Miss,
    #[case] said: &str,
) {
    assert_eq!(words(&held, None, true, miss), said);
}

#[rstest]
#[case::some_found("desktop", &["/people/a/Desktop/x.txt", "/people/a/Desktop/b/y.txt"], false, "I found x.txt and b/y.txt on your desktop. Which one?")]
#[case::more_found("desktop", &["/people/a/Desktop/x.txt"], true, "I found x.txt, and more, on your desktop. Which one?")]
#[case::anywhere("anywhere", &["/people/a/Desktop/x.txt"], false, &format!("I found {} in the places I can look. Which one?", tilde("Desktop/x.txt")))]
fn walk_reprompt_what_code_found_is_listed(
    #[case] place: &str,
    #[case] paths: &[&str],
    #[case] more: bool,
    #[case] said: &str,
) {
    let held = fact("file", "file", &json!({}));
    assert_eq!(
        words(&held, Some((place, paths, more)), true, Miss::First),
        said
    );
}

#[rstest]
#[case::a_file("file", "I found no file on your desktop.")]
#[case::a_folder("folder", "I found no folder on your desktop.")]
fn walk_reprompt_that_nothing_was_found_is_said(#[case] form: &str, #[case] said: &str) {
    let held = fact("it", form, &json!({}));
    let words = words(&held, Some(("desktop", &[], false)), true, Miss::First);
    assert_eq!(
        words,
        format!(
            "{said} Give its path, for example Red, or say where it is: on your desktop, in your documents or in your downloads. Not sure where? Say so."
        )
    );
}

#[test]
fn walk_reprompt_with_no_place_to_look_only_the_path_is_asked_for() {
    let held = fact("it", "folder", &json!({}));
    assert_eq!(
        words(&held, None, false, Miss::First),
        "I still need the it: a folder on this device. Give its path, for example Red."
    );
}

/// `WALK-reprompt`: which job, and the outright question.
#[test]
fn walk_reprompt_no_two_askings_in_a_row_have_the_same_words() {
    let misses = [None, Some(Miss::First), Some(Miss::Again), Some(Miss::Last)];
    let jobs = misses.map(|miss| which(&kept_jobs(), miss));
    let yes = misses.map(|miss| outright("Send it?", miss));
    assert_eq!(
        jobs,
        [
            WHICH,
            "I can do these: 1. Add a folder Thread Flow works in. 2. Add a weave Thread Flow runs. Say the number of one, or what it does.",
            "I need to know which one before I can ask for the rest. 1. Add a folder Thread Flow works in. 2. Add a weave Thread Flow runs. For example: the first one. You can also stop.",
            "I will not ask which again. What I can do is this: 1. Add a folder Thread Flow works in. 2. Add a weave Thread Flow runs. Say one now, or say stop and nothing is done.",
        ]
    );
    assert_eq!(
        yes,
        [
            "Send it?",
            "Send it? Say yes to go on, say what to change, or say stop.",
            "Nothing is done yet, and nothing will be without a yes. Send it? Say yes, say what to change, or say stop.",
            "I will not ask again. This waits for a yes: Send it? Without one, nothing is done.",
        ]
    );
}

/// `WALK-misses`: which job is asked for as often as a fact is, and then the
/// walk ends.
#[test]
fn walk_misses_which_job_is_asked_three_times_more_and_then_the_walk_ends() {
    let home = home();
    let none = r#"{"job": null, "say": "Which one?"}"#;
    let (mut talk, first) = Talk::opens(&home, kept_jobs(), "help me", &[none]);
    let asked = [(); 3].map(|()| talk.answer("that", &[none]).field("question"));
    let last = talk.answer("that", &[none]);
    let misses =
        [Miss::First, Miss::Again, Miss::Last].map(|miss| json!(which(&kept_jobs(), Some(miss))));
    assert_eq!((first.field("question"), asked), (json!(WHICH), misses));
    assert_eq!(
        (
            last.field("stopped"),
            last.field("said"),
            last.field("walk")
        ),
        (
            json!(true),
            json!(
                "I could not get which of these you want, so I stopped. Nothing was done with what you gave."
            ),
            json!({})
        )
    );
}

/// `WALK-misses`: the misses are one fact's own: they start again with the
/// next fact, and stand while something else is taken.
#[test]
fn walk_misses_are_counted_for_one_fact_at_a_time() {
    let home = home();
    let mut talk = Talk::of_a_weave(&home);
    let missed = talk.answer("hm", &["{}"]).working("misses");
    let beside = talk.answer("call it Tiny", &[r#"{"slots": {"name": "Tiny"}}"#]);
    let again = talk.answer("hm", &["{}"]).working("misses");
    talk.answer("that name is wrong", &[r#"{"again": "name"}"#]);
    let next = talk.answer(
        "~/Desktop/tiny.stol.json",
        &[r#"{"slots": {"file": "~/Desktop/tiny.stol.json"}}"#],
    );
    let of_the_next = talk.answer("hm", &["{}"]).working("misses");
    assert_eq!(
        (
            missed,
            beside.working("misses"),
            beside.working("heard"),
            again,
            next.field("question"),
            next.working("misses"),
            of_the_next
        ),
        (
            json!(1),
            json!(1),
            Value::Null,
            json!(2),
            json!(q_name()),
            Value::Null,
            json!(1)
        )
    );
}

/// `WALK-misses`: how often is a setting.
#[test]
fn walk_misses_how_often_is_a_setting() {
    let mut given = Given::says(&["{}"]);
    given.settings.misses = 1;
    let ran = given.run(
        json!({"walk": {"wanted": wanted(), "asked": "file"}, "answered": true, "answer": "hm"}),
    );
    assert!(
        ran.field("question")
            .to_string()
            .contains("I will not ask for the file again."),
        "{ran:?}"
    );
}

/// `WALK-reprompt`: the last time, what is already found where the person
/// said stands, and no other place is read.
#[test]
fn walk_reprompt_the_last_time_lists_what_was_found_where_the_person_said() {
    let home = home();
    let mut given = Given::says(&["{}"]).at(&home);
    given.settings.misses = 1;
    let ran = given.run(json!({
        "walk": {"wanted": wanted(), "asked": "file", "looked": {"file": "~/work"}},
        "answered": true,
        "answer": "hm",
    }));
    assert_eq!(
        ran.field("question"),
        json!(format!(
            "I will not ask for the file again. I found other.stol.json in {}. Give the file now, or say stop and nothing is done.",
            tilde("work")
        ))
    );
}

/// `WALK-questions`: a run with nothing to read asks the fact's own question.
#[test]
fn walk_questions_a_run_with_nothing_to_read_is_no_miss() {
    let ran = Given::says(&["{}"]).run(json!({"walk": {"wanted": wanted(), "asked": "file"}}));
    assert_eq!(
        (ran.field("question"), ran.working("misses"), ran.sent.len()),
        (json!(Q_FILE), Value::Null, 0)
    );
}

/// `WALK-stop`: stopping is an answer wherever it is given: what was given
/// stands, the record is not complete, and nothing more is asked or read.
#[test]
fn walk_stop_the_person_stops_and_the_record_says_so() {
    let home = home();
    let mut talk = Talk::of_the_tiny_one(&home);
    let ran = talk.answer(
        "never mind",
        &[r#"{"slots": {"file": {"in": "documents"}, "name": "never mind"}, "stop": true}"#],
    );
    assert_eq!(
        (
            ran.field("stopped"),
            ran.field("complete"),
            ran.asks(),
            ran.field("have"),
            ran.field("walk"),
            ran.sent.len()
        ),
        (
            json!(true),
            json!(false),
            (
                Value::Null,
                json!("You stopped this. Nothing was done with what you gave.")
            ),
            json!({"file": home.here("HERE/Desktop/tiny.stol.json")}),
            json!({"job": "add-a-weave", "wanted": wanted()}),
            1
        )
    );
}

#[test]
fn walk_stop_the_person_stops_before_a_job_is_chosen() {
    let home = home();
    let (_, ran) = Talk::opens(
        &home,
        kept_jobs(),
        "forget it",
        &[r#"{"job": "add-a-weave", "stop": true}"#],
    );
    assert_eq!(
        (ran.field("stopped"), ran.field("walk")),
        (json!(true), json!({}))
    );
}

/// A name, and a note the job can do without.
fn with_a_note() -> Value {
    json!([
        fact("name", "text", &json!({})),
        fact("note", "text", &json!({"optional": true})),
        fact("port", "port", &json!({})),
    ])
}

/// `WALK-skip`: a fact the job can do without is left out and not asked for
/// again, and may still be given later.
#[test]
fn walk_skip_an_optional_fact_is_left_out_until_the_person_gives_it() {
    let home = home();
    let mut talk = Talk::of(&home, &with_a_note());
    talk.answer("Tiny", &[r#"{"slots": {"name": "Tiny"}}"#]);
    let left_out = talk.answer("no note", &[r#"{"slots": {"note": null}, "skip": true}"#]);
    let given = talk.answer(
        "port 80, and the note is Red",
        &[r#"{"slots": {"note": "Red", "port": 80}}"#],
    );
    assert_eq!(
        (
            left_out.working("asked"),
            left_out.working("skipped"),
            left_out.asks(),
            given.field("complete"),
            given.field("have"),
            given.working("skipped"),
        ),
        (
            json!("port"),
            json!(["note"]),
            (json!("What port?"), Value::Null),
            json!(true),
            json!({"name": "Tiny", "note": "Red", "port": 80}),
            Value::Null,
        )
    );
}

/// `WALK-skip`: a fact left out stays so while the others are asked for and
/// given, and the record is complete without it.
#[test]
fn walk_skip_a_fact_left_out_stays_left_out_to_the_end() {
    let home = home();
    let mut talk = Talk::of(&home, &with_a_note());
    talk.answer("Tiny", &[r#"{"slots": {"name": "Tiny"}}"#]);
    talk.answer("no note", &[r#"{"skip": true}"#]);
    let missed = talk.answer("hm", &["{}"]);
    let given = talk.answer("port 80", &[r#"{"slots": {"port": 80}}"#]);
    assert_eq!(
        (
            missed.working("asked"),
            given.field("complete"),
            given.working("skipped")
        ),
        (json!("port"), json!(true), json!(["note"]))
    );
}

/// `WALK-skip`: a fact left out may be asked for again.
#[test]
fn walk_skip_a_fact_left_out_can_be_taken_up_again() {
    let home = home();
    let mut talk = Talk::of(&home, &with_a_note());
    talk.answer("Tiny", &[r#"{"slots": {"name": "Tiny"}}"#]);
    talk.answer("no note", &[r#"{"skip": true}"#]);
    let ran = talk.answer("I do want a note", &[r#"{"again": "note"}"#]);
    assert_eq!(
        (ran.field("question"), ran.working("skipped")),
        (json!("What note?"), Value::Null)
    );
}

/// `WALK-skip`: a fact the job needs cannot be left out, and the person is
/// told so; a fact the same words gave is not.
#[rstest]
#[case::needed(r#"{"skip": true}"#, json!("I cannot go on without the name."), json!({}))]
#[case::given(r#"{"slots": {"name": "Tiny"}, "skip": true}"#, Value::Null, json!({"name": "Tiny"}))]
fn walk_skip_a_fact_the_job_needs_is_still_asked_for(
    #[case] reply: &str,
    #[case] said: Value,
    #[case] have: Value,
) {
    let home = home();
    let ran = Talk::of(&home, &with_a_note()).answer("I would rather not", &[reply]);
    assert_eq!((ran.field("said"), ran.field("have")), (said, have));
}

/// A talk of a job that is hard to undo, with both its facts given and the
/// yes asked for, and what the first run gave.
fn costly(home: &common::Scratch) -> (Talk<'_>, Ran) {
    let jobs = common::Scratch::new("costly");
    jobs.file(
        "send.json",
        &json!({
            "for": "Send a file.",
            "confirm": "Send {file} to {who}? It cannot be taken back.",
            "wanted": [fact("file", "file", &json!({})), fact("who", "text", &json!({}))],
        })
        .to_string(),
    );
    let read = thread_flow_walk::job::jobs(&jobs.root().to_string_lossy()).expect("the job");
    Talk::opens(
        home,
        read,
        "send it to Kim",
        &[r#"{"job": "send", "slots": {"file": "~/Desktop/tiny.stol.json", "who": "Kim"}}"#],
    )
}

/// `WALK-confirm`: every value is shown, and the record waits.
#[test]
fn walk_confirm_every_value_is_shown_and_the_record_is_not_complete() {
    let home = home();
    let (_, ran) = costly(&home);
    assert_eq!(
        (
            ran.asks(),
            ran.field("complete"),
            ran.working("confirming"),
            ran.working("asked")
        ),
        (
            (
                json!(format!(
                    "Send {} to Kim? It cannot be taken back.",
                    tilde("Desktop/tiny.stol.json")
                )),
                Value::Null
            ),
            json!(false),
            json!(true),
            Value::Null
        )
    );
}

/// `WALK-confirm`: only a yes the model read, with nothing changed beside
/// it, completes the record.
#[rstest]
#[case::a_yes(r#"{"yes": true}"#, true)]
#[case::a_yes_that_says_the_same_value(r#"{"yes": true, "slots": {"who": "Kim"}}"#, true)]
#[case::a_yes_with_another_value(r#"{"yes": true, "slots": {"who": "Lee"}}"#, false)]
#[case::a_yes_that_takes_one_back(r#"{"yes": true, "again": "who"}"#, false)]
#[case::a_no(r#"{"yes": false}"#, false)]
#[case::nothing_said("{}", false)]
#[case::words("yes", false)]
fn walk_confirm_only_a_plain_yes_completes_the_record(#[case] reply: &str, #[case] done: bool) {
    let home = home();
    let ran = costly(&home).0.answer("the answer", &[reply]);
    assert_eq!(ran.field("complete"), json!(done));
}

/// `WALK-confirm`: a value changed is shown in a new question, and a value
/// taken back is asked for, and then the yes again.
#[test]
fn walk_confirm_a_changed_value_is_asked_about_anew() {
    let home = home();
    let (mut talk, _) = costly(&home);
    let changed = talk.answer("to Lee", &[r#"{"yes": false, "slots": {"who": "Lee"}}"#]);
    let taken_back = talk.answer("someone else", &[r#"{"yes": false, "again": "who"}"#]);
    let given = talk.answer("Ada", &[r#"{"slots": {"who": "Ada"}}"#]);
    assert_eq!(
        (
            changed.field("question"),
            taken_back.field("question"),
            taken_back.working("confirming"),
            given.field("question"),
            given.field("complete"),
        ),
        (
            json!(format!(
                "Send {} to Lee? It cannot be taken back.",
                tilde("Desktop/tiny.stol.json")
            )),
            json!("What who?"),
            Value::Null,
            json!(format!(
                "Send {} to Ada? It cannot be taken back.",
                tilde("Desktop/tiny.stol.json")
            )),
            json!(false),
        )
    );
}

/// `WALK-confirm`, `WALK-misses`: without a yes the walk ends, not complete.
#[test]
fn walk_confirm_without_a_yes_the_walk_ends_and_nothing_is_complete() {
    let home = home();
    let (mut talk, _) = costly(&home);
    let no = r#"{"yes": false}"#;
    let first = talk.answer("hm", &[no]);
    let asked = [(); 2].map(|()| talk.answer("hm", &[no]).working("misses"));
    let last = talk.answer("hm", &[no]);
    assert_eq!(
        (first.asks(), asked),
        (
            (
                json!(format!(
                    "Send {} to Kim? It cannot be taken back. Say yes to go on, say what to change, or say stop.",
                    tilde("Desktop/tiny.stol.json")
                )),
                json!("That was not a yes.")
            ),
            [json!(2), json!(3)]
        )
    );
    assert_eq!(
        (
            last.field("stopped"),
            last.field("complete"),
            last.field("said")
        ),
        (
            json!(true),
            json!(false),
            json!("I could not get a yes, so I stopped. Nothing was done with what you gave.")
        )
    );
}

/// `WALK-confirm-prompt`: the confirming call is told what a yes is to.
#[test]
fn walk_confirm_prompt_the_call_shows_the_values_and_asks_for_a_yes() {
    let home = home();
    let ran = costly(&home).0.answer("go on then", &[r#"{"yes": true}"#]);
    assert_eq!(
        ran.handed(0),
        format!(
            "Job: Send a file.\nSlots:\n- file: a file on this device. The file of it. Example: Red\n  Have: {}\n- who: one line of text, at most 200 bytes. The who of it. Example: Red\n  Have: Kim\nPlaces: desktop, documents, downloads. When they do not know where: anywhere\nAsked for: a yes to going on with these values\nThe person's answer:\ngo on then",
            tilde("Desktop/tiny.stol.json")
        )
    );
}

/// `WALK-confirm`: a file that is gone by the time of the yes is asked for,
/// and the yes is not read.
#[test]
fn walk_confirm_a_yes_to_a_file_that_is_gone_is_not_taken() {
    let home = home();
    let (mut talk, _) = costly(&home);
    std::fs::remove_file(home.root().join("Desktop/tiny.stol.json")).expect("the file goes");
    let ran = talk.answer("yes", &[r#"{"yes": true}"#]);
    assert_eq!(
        (ran.field("complete"), ran.field("question"), ran.sent.len()),
        (json!(false), json!("What file?"), 0)
    );
}
