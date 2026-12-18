// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Everything one thing the person typed gives (`WALK-takes-all`), what
//! changes an earlier answer (`WALK-corrects`), and the calls that takes
//! (`WALK-calls`).

mod common;

use common::tilde;
use common::walked::{
    Given, Q_FILE, Talk, fact, home, home_of_two, kept_jobs, plain, q_name, wanted,
};
use rstest::rstest;
use serde_json::{Value, json};
use thread_flow_walk::read::{JOB_PROMPT, PROMPT};

const BY_PLACE: &str =
    r#"{"job": "add-a-weave", "slots": {"file": {"in": "desktop"}, "name": null}}"#;

/// `WALK-choose`, `WALK-takes-all`: the statement chooses the job and gives
/// the file: one call, and one more to pick among what is on the desktop.
#[test]
fn walk_takes_all_the_statement_chooses_the_job_and_gives_the_file() {
    let home = home();
    let (_, ran) = Talk::opens(
        &home,
        kept_jobs(),
        "add the tiny weave on my desktop",
        &[
            BY_PLACE,
            r#"{"slots": {"file": "~/Desktop/tiny.stol.json"}}"#,
        ],
    );
    assert_eq!(
        (
            ran.working("job"),
            ran.field("have"),
            ran.asks(),
            ran.working("looked"),
            (ran.prompt(0), ran.prompt(1)),
            ran.sent.len()
        ),
        (
            json!("add-a-weave"),
            json!({"file": home.here("HERE/Desktop/tiny.stol.json")}),
            (json!(q_name()), Value::Null),
            json!({"file": "desktop"}),
            (json!(JOB_PROMPT), json!(PROMPT)),
            2
        )
    );
}

/// `WALK-prompt`: the call that picks is shown the one slot, what was found,
/// and the same words, and no place to name.
#[test]
fn walk_candidates_the_call_that_picks_is_shown_the_slot_and_what_was_found() {
    let home = home_of_two();
    let (_, ran) = Talk::opens(
        &home,
        kept_jobs(),
        "add the tiny weave on my desktop",
        &[BY_PLACE, r#"{"slots": {"file": null}}"#],
    );
    assert_eq!(
        ran.handed(1),
        format!(
            "Job: Add a weave Thread Flow runs.\nSlots:\n- file: a file on this device ending in .stol.json. The file that holds the weave. Example: ~/work/tiny.stol.json\n  1. {}\n  2. {}\nAsked for: file\nThe person's answer:\nadd the tiny weave on my desktop",
            tilde("Desktop/loop.stol.json"),
            tilde("Desktop/tiny.stol.json")
        )
    );
}

/// `WALK-takes-all`: a statement that gives everything is complete at once.
#[test]
fn walk_takes_all_a_statement_that_gives_every_fact_asks_nothing() {
    let home = home();
    let (_, ran) = Talk::opens(
        &home,
        kept_jobs(),
        "add ~/work/other.stol.json as Other",
        &[
            r#"{"job": "add-a-weave", "slots": {"file": "~/work/other.stol.json", "name": "Other"}}"#,
        ],
    );
    assert_eq!(
        (ran.field("have"), ran.field("complete"), ran.sent.len()),
        (
            json!({"file": home.here("HERE/work/other.stol.json"), "name": "Other"}),
            json!(true),
            1
        )
    );
}

/// `WALK-takes-all`: an answer that gives another fact than the one asked is
/// taken, said back, and only what is missing is asked for.
#[test]
fn walk_takes_all_another_fact_than_the_one_asked_is_kept_and_said_back() {
    let home = home();
    let ran = Talk::of_a_weave(&home).answer(
        "I will call it Tiny",
        &[r#"{"slots": {"file": null, "name": "Tiny"}}"#],
    );
    assert_eq!(
        (
            ran.field("have"),
            ran.asks(),
            ran.working("misses"),
            ran.working("heard")
        ),
        (
            json!({"name": "Tiny"}),
            (
                json!(format!("I have the name Tiny. {Q_FILE}")),
                Value::Null
            ),
            Value::Null,
            Value::Null,
        )
    );
}

/// `WALK-takes-all`, `WALK-reprompt`: one fact taken beside one that cannot
/// be: both are said.
#[test]
fn walk_takes_all_a_fact_taken_beside_one_refused_says_both() {
    let home = home();
    let ran = Talk::of(&home, &plain()).answer(
        "Tiny, port 70000, the green one",
        &[r#"{"slots": {"name": "Tiny", "port": 70000, "colour": "green"}}"#],
    );
    assert_eq!(
        (ran.field("have"), ran.asks()),
        (
            json!({"name": "Tiny", "colour": "green"}),
            (
                json!(
                    "I have the name Tiny and the colour green. I still need the port, for example 8080."
                ),
                json!("I read 70000. That is not a whole number from 1 to 65535.")
            )
        )
    );
}

/// `WALK-corrects`: an earlier fact is replaced while the one asked for is
/// given too.
#[test]
fn walk_corrects_an_earlier_fact_is_replaced_beside_the_one_asked_for() {
    let home = home();
    let ran = Talk::of_the_tiny_one(&home).answer(
        "call it Other, and use ~/work/other.stol.json instead",
        &[r#"{"slots": {"file": "~/work/other.stol.json", "name": "Other"}}"#],
    );
    assert_eq!(
        (ran.field("have"), ran.field("complete")),
        (
            json!({"file": home.here("HERE/work/other.stol.json"), "name": "Other"}),
            json!(true)
        )
    );
}

/// `WALK-corrects`: a correction that cannot be used is asked for again, and
/// the value the person took back is not kept.
#[test]
fn walk_corrects_a_correction_that_cannot_be_used_does_not_keep_the_old_value() {
    let home = home();
    let ran = Talk::of_the_tiny_one(&home).answer(
        "call it Tiny, but the file is ~/work/gone.stol.json",
        &[r#"{"slots": {"file": "~/work/gone.stol.json", "name": "Tiny"}}"#],
    );
    assert_eq!(
        (
            ran.field("have"),
            ran.field("complete"),
            ran.working("asked"),
            ran.working("misses"),
            ran.field("said")
        ),
        (
            json!({"name": "Tiny"}),
            json!(false),
            json!("file"),
            json!(1),
            json!("I read ~/work/gone.stol.json. No file is at that path.")
        )
    );
}

/// `WALK-corrects`: the place a path was found at is dropped once the person
/// gives one elsewhere, and kept while they stay there.
#[rstest]
#[case::elsewhere("~/work/other.stol.json", Value::Null)]
#[case::there("~/Desktop/loop.stol.json", json!({"file": "desktop"}))]
fn walk_corrects_the_place_looked_in_is_kept_only_while_the_path_is_there(
    #[case] path: &str,
    #[case] looked: Value,
) {
    let home = home_of_two();
    let reply = json!({"slots": {"file": path}}).to_string();
    let ran = Talk::of_the_tiny_one(&home).answer("no, another one", &[&reply]);
    assert_eq!(
        (ran.field("have")["file"].clone(), ran.working("looked")),
        (json!(home.here(&path.replace('~', "HERE"))), looked)
    );
}

/// `WALK-corrects`: "let me change the file", with no new one: the old one
/// is let go and asked for.
#[test]
fn walk_corrects_an_earlier_answer_is_let_go_to_be_given_again() {
    let home = home();
    let ran = Talk::of_the_tiny_one(&home).answer(
        "wait, I want to change the file",
        &[r#"{"slots": {"file": null, "name": null}, "again": "file"}"#],
    );
    assert_eq!(
        (
            ran.field("have"),
            ran.asks(),
            ran.working("asked"),
            ran.working("misses")
        ),
        (
            json!({}),
            (json!(Q_FILE), Value::Null),
            json!("file"),
            Value::Null
        )
    );
}

/// `WALK-corrects`: letting go of a later fact keeps asking for the first
/// one missing, in other words than before.
#[test]
fn walk_corrects_letting_a_later_fact_go_asks_on_in_other_words() {
    let home = home();
    let mut talk = Talk::of_a_weave(&home);
    talk.answer("call it Tiny", &[r#"{"slots": {"name": "Tiny"}}"#]);
    let ran = talk.answer("not that name", &[r#"{"again": "name"}"#]);
    assert_eq!(
        (
            ran.field("have"),
            ran.field("question"),
            ran.working("misses")
        ),
        (
            json!({}),
            json!(format!("All right. {Q_FILE}")),
            Value::Null
        )
    );
}

/// `WALK-corrects`: asking to change what was never given, or what the job
/// does not have, is an answer that gave nothing.
#[rstest]
#[case::the_fact_asked_for("file")]
#[case::no_fact("colour")]
#[case::another_job_when_none_was_chosen("job")]
fn walk_corrects_there_is_nothing_to_let_go(#[case] again: &str) {
    let home = home();
    let reply = json!({"again": again}).to_string();
    let ran = Talk::of(&home, &wanted()).answer("change it", &[&reply]);
    assert_eq!(
        (ran.working("misses"), ran.working("asked"), ran.sent.len()),
        (json!(1), json!("file"), 1)
    );
}

/// `WALK-corrects`: only a job the model chose is let go, and only when the
/// person wants another.
#[rstest]
#[case::no_fact_and_not_the_job("colour", json!({"wanted": wanted(), "asked": "file", "job": "add-a-weave"}), json!("add-a-weave"))]
#[case::facts_the_record_brought_itself("job", json!({"wanted": wanted(), "asked": "file"}), Value::Null)]
fn walk_corrects_the_job_stands_unless_the_person_wants_another(
    #[case] again: &str,
    #[case] working: Value,
    #[case] job: Value,
) {
    let reply = json!({"again": again}).to_string();
    let ran = Given::says(&[&reply]).with_jobs().run(json!({
        "walk": working,
        "answered": true,
        "answer": "change it",
    }));
    assert_eq!(
        (ran.working("job"), ran.working("asked"), ran.sent.len()),
        (job, json!("file"), 1)
    );
}

/// `WALK-corrects`, `WALK-prompt`: an earlier file corrected by its place is
/// picked by a call that asks for that file, and not for the name.
#[test]
fn walk_corrects_an_earlier_file_is_picked_at_another_place() {
    let home = home();
    let ran = Talk::of_the_tiny_one(&home).answer(
        "no, the one in ~/work",
        &[
            r#"{"slots": {"file": {"in": "~/work"}}}"#,
            r#"{"slots": {"file": "~/work/other.stol.json"}}"#,
        ],
    );
    assert!(
        ran.handed(1).contains("\nAsked for: file\n"),
        "{}",
        ran.handed(1)
    );
    assert_eq!(
        ran.field("question"),
        json!(format!(
            "What do you want to call the weave at {}?",
            tilde("work/other.stol.json")
        ))
    );
}

/// `WALK-corrects`: the job is an earlier answer too. The same words choose
/// another, and what the new job wants too is not asked for again.
#[test]
fn walk_corrects_another_job_is_chosen_from_the_same_words() {
    let home = home();
    let mut talk = Talk::of_a_weave(&home);
    talk.answer("call it Work", &[r#"{"slots": {"name": "Work"}}"#]);
    let ran = talk.answer(
        "no, I meant the folder ~/work",
        &[
            r#"{"again": "job"}"#,
            r#"{"job": "add-a-folder", "slots": {"path": "~/work"}}"#,
        ],
    );
    assert_eq!(
        (
            ran.working("job"),
            ran.field("have"),
            ran.field("complete"),
            ran.prompt(1),
            ran.sent.len()
        ),
        (
            json!("add-a-folder"),
            json!({"path": home.here("HERE/work"), "name": "Work"}),
            json!(true),
            json!(JOB_PROMPT),
            2
        )
    );
}

/// `WALK-corrects`: words that let the job go and settle no other ask which,
/// with no miss counted.
#[test]
fn walk_corrects_another_job_that_is_not_settled_is_asked_for() {
    let home = home();
    let ran = Talk::of_a_weave(&home).answer(
        "no, something else",
        &[
            r#"{"again": "job"}"#,
            r#"{"job": null, "say": "Which one, then?"}"#,
        ],
    );
    assert_eq!(
        (ran.asks(), ran.field("walk")),
        (
            (json!(common::walked::WHICH), json!("Which one, then?")),
            json!({})
        )
    );
}

/// `WALK-calls`: a run makes two calls at most. Another job whose folder is
/// said by its place is asked for from what was found, with no third call.
#[test]
fn walk_calls_no_run_makes_a_third_call() {
    let home = home();
    let ran = Talk::of_a_weave(&home).answer(
        "no, I meant the folder on my desktop",
        &[
            r#"{"again": "job"}"#,
            r#"{"job": "add-a-folder", "slots": {"path": {"in": "desktop"}}}"#,
        ],
    );
    assert_eq!(
        (ran.field("question"), ran.working("looked"), ran.sent.len()),
        (
            json!(format!(
                "I found {} on your desktop. Which one?",
                tilde("Desktop")
            )),
            json!({"path": "desktop"}),
            2
        )
    );
}

/// `WALK-calls`: where nothing is found there is nothing to pick, and no
/// second call.
#[test]
fn walk_calls_a_place_with_nothing_in_it_costs_no_second_call() {
    let home = home();
    let ran = Talk::of_a_weave(&home).answer(
        "the one in my documents",
        &[r#"{"slots": {"file": {"in": "documents"}}}"#],
    );
    assert_eq!(
        (ran.field("question"), ran.sent.len()),
        (
            json!(
                "I found no file ending in .stol.json in your documents. Give its path, for example ~/work/tiny.stol.json, or say where it is: on your desktop, in your documents or in your downloads. Not sure where? Say so."
            ),
            1
        )
    );
}

/// `WALK-calls`: once a place was said, the next answer is read with what is
/// there, so it needs one call.
#[test]
fn walk_calls_an_answer_about_the_files_listed_is_one_call() {
    let home = home_of_two();
    let mut talk = Talk::of_a_weave(&home);
    talk.answer(
        "the one on my desktop",
        &[
            r#"{"slots": {"file": {"in": "desktop"}}}"#,
            r#"{"slots": {"file": null}}"#,
        ],
    );
    let ran = talk.answer(
        "the second one",
        &[r#"{"slots": {"file": "~/Desktop/tiny.stol.json"}}"#],
    );
    assert_eq!(
        (ran.field("question"), ran.working("misses"), ran.sent.len()),
        (json!(q_name()), Value::Null, 1)
    );
}

/// `WALK-places`: a folder's path, in either shape the model may give it,
/// says where a file is.
#[rstest]
#[case::as_a_place(r#"{"slots": {"file": {"in": "~/work"}}}"#)]
#[case::as_the_file(r#"{"slots": {"file": "~/work"}}"#)]
fn walk_places_a_folders_path_says_where_the_file_is(#[case] reply: &str) {
    let home = home();
    let ran = Talk::of_a_weave(&home).answer(
        "it is in ~/work",
        &[reply, r#"{"slots": {"file": "~/work/other.stol.json"}}"#],
    );
    assert_eq!(
        (ran.field("have"), ran.working("looked"), ran.sent.len()),
        (
            json!({"file": home.here("HERE/work/other.stol.json")}),
            json!({"file": home.here("HERE/work")}),
            2
        )
    );
}

/// `WALK-checked`: in the call that picks, only what code listed is taken.
#[rstest]
#[case::a_file_that_is_there_and_not_listed("~/work/other.stol.json")]
#[case::a_file_that_is_not_there("~/Desktop/blue.stol.json")]
fn walk_checked_a_pick_that_was_not_listed_is_not_taken(#[case] picked: &str) {
    let home = home();
    let reply = json!({"slots": {"file": picked}}).to_string();
    let ran = Talk::of_a_weave(&home).answer(
        "the one on my desktop",
        &[r#"{"slots": {"file": {"in": "desktop"}}}"#, &reply],
    );
    assert_eq!(
        (ran.field("have"), ran.field("question")),
        (
            json!({}),
            json!("I found tiny.stol.json on your desktop. Which one?")
        )
    );
}

/// `WALK-places`: a place is for a path. For any other fact it is no value.
#[test]
fn walk_places_a_place_for_a_fact_that_is_no_path_is_refused() {
    let home = home();
    let ran = Talk::of(&home, &plain()).answer(
        "on my desktop",
        &[r#"{"slots": {"name": {"in": "desktop"}}}"#],
    );
    assert_eq!(
        (ran.field("said"), ran.sent.len()),
        (
            json!("I read desktop. That is not one line of text, at most 200 bytes."),
            1
        )
    );
}

/// `WALK-candidates`: the paths of one call are capped over all its facts.
#[test]
fn walk_candidates_one_call_lists_no_more_than_its_cap_over_every_fact() {
    let home = home();
    for at in 0..15 {
        home.file(&format!("Desktop/a/{at:02}.txt"), "");
    }
    let list = json!([
        fact("from", "file", &json!({})),
        fact("to", "file", &json!({}))
    ]);
    let mut given = Given::says(&["{}"]).at(&home);
    given.settings.search.millis = 60_000;
    let ran = given.run(json!({
        "walk": {"wanted": list, "asked": "from", "looked": {"from": "desktop", "to": "desktop"}},
        "answered": true,
        "answer": "those",
    }));
    let listed = ran
        .handed(0)
        .matches(&format!(
            "{}{}",
            tilde("Desktop"),
            std::path::MAIN_SEPARATOR
        ))
        .count();
    assert_eq!(
        (listed, ran.handed(0).matches("More were found").count()),
        (20, 1)
    );
}

/// `WALK-record`: working fields of another shape than the command writes
/// are none.
#[test]
fn walk_record_working_fields_that_are_not_the_commands_own_are_passed_over() {
    let home = home();
    let ran = Given::says(&["{}"]).at(&home).run(json!({
        "walk": {"wanted": wanted(), "asked": "file", "looked": {"file": "attic", "name": "desktop", "other": 7}, "skipped": "file", "misses": "three", "confirming": true},
        "have": ["file"],
        "answered": true,
        "answer": "those",
    }));
    assert_eq!(
        (
            ran.working("looked"),
            ran.working("skipped"),
            ran.working("misses"),
            ran.working("confirming"),
            ran.prompt(0)
        ),
        (
            Value::Null,
            Value::Null,
            json!(1),
            Value::Null,
            json!(PROMPT)
        )
    );
}
