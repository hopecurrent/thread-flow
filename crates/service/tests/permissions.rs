// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The permissions check (`src/permissions.rs`, `C-actions-checked`): the
//! rows, the kind of each tool, whether a path is inside the working folder,
//! and the check's answer for one tool call.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

mod common;

use common::{FOLDER, Op, PickyFiles};
use rstest::rstest;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use thread_flow_protocol::{ActionKind, LIMITS, Permission, PermissionRow};
use thread_flow_service::fakes::{FileRequest, MemoryFiles};
use thread_flow_service::permissions::{
    ADD_WEAVE, CHECKED_BY, Checked, Lines, NAME_BYTES, NEEDS_MOST, Permissions, SUMMARY_BYTES,
    check, inside, kind_of, showable,
};

const KINDS: [ActionKind; 11] = [
    ActionKind::CallAi,
    ActionKind::Send,
    ActionKind::WriteEntry,
    ActionKind::ChangeDefinition,
    ActionKind::Erase,
    ActionKind::ReadSource,
    ActionKind::ChangeFile,
    ActionKind::Publish,
    ActionKind::Merge,
    ActionKind::Schedule,
    ActionKind::AccountOrMoney,
];

fn everything_alone() -> Permissions {
    KINDS.into_iter().fold(Permissions::none(), |p, kind| {
        p.with(kind, Permission::Alone)
    })
}

fn checked(permissions: &Permissions, files: &MemoryFiles, tool: &str, args: &Value) -> Checked {
    check(permissions, files, Path::new(FOLDER), tool, args)
}

fn proposing() -> Permissions {
    Permissions::none()
        .with(ActionKind::ChangeFile, Permission::Propose)
        .with(ActionKind::Send, Permission::Propose)
}

fn email_args(to: &str, body: &str) -> Value {
    json!({ "to": [to], "subject": "Hello", "body": body })
}

fn within(files: &MemoryFiles, path: &str) -> Result<PathBuf, String> {
    inside(files, Path::new(FOLDER), path)
}

#[rstest]
#[case(ActionKind::CallAi)]
#[case(ActionKind::Send)]
#[case(ActionKind::WriteEntry)]
#[case(ActionKind::ChangeDefinition)]
#[case(ActionKind::Erase)]
#[case(ActionKind::ReadSource)]
#[case(ActionKind::ChangeFile)]
#[case(ActionKind::Publish)]
#[case(ActionKind::Merge)]
#[case(ActionKind::Schedule)]
#[case(ActionKind::AccountOrMoney)]
fn permissions_none_says_never_for_each_kind(#[case] kind: ActionKind) {
    assert_eq!(Permissions::none().get(kind), Permission::Never, "{kind:?}");
}

#[test]
fn permissions_none_has_no_row() {
    assert!(Permissions::none().rows().is_empty());
}

#[rstest]
#[case(ActionKind::CallAi, Permission::Alone)]
#[case(ActionKind::WriteEntry, Permission::Alone)]
#[case(ActionKind::ChangeFile, Permission::Alone)]
#[case(ActionKind::Publish, Permission::Propose)]
#[case(ActionKind::Send, Permission::Propose)]
#[case(ActionKind::ReadSource, Permission::Propose)]
#[case(ActionKind::Schedule, Permission::Propose)]
#[case(ActionKind::AccountOrMoney, Permission::Propose)]
#[case(ActionKind::Erase, Permission::Never)]
#[case(ActionKind::ChangeDefinition, Permission::Never)]
fn permissions_for_a_new_character_are_the_documented_rows(
    #[case] kind: ActionKind,
    #[case] permission: Permission,
) {
    assert_eq!(
        Permissions::for_a_new_character().get(kind),
        permission,
        "{kind:?}"
    );
}

#[test]
fn permissions_for_a_new_character_has_a_row_for_every_kind_but_merge() {
    assert_eq!(
        Permissions::for_a_new_character().rows().len(),
        KINDS.len() - 1
    );
    assert_eq!(
        Permissions::for_a_new_character().get(ActionKind::Merge),
        Permission::Never
    );
}

#[test]
fn permissions_with_sets_one_kind_and_leaves_the_rest() {
    let set = Permissions::none().with(ActionKind::Send, Permission::Propose);
    assert_eq!(set.get(ActionKind::Send), Permission::Propose);
    assert_eq!(set.get(ActionKind::ChangeFile), Permission::Never);
}

#[test]
fn permissions_with_puts_a_later_setting_in_place_of_an_earlier_one() {
    let set = Permissions::for_a_new_character().with(ActionKind::ChangeFile, Permission::Never);
    assert_eq!(set.get(ActionKind::ChangeFile), Permission::Never);
    assert_eq!(set.rows().len(), KINDS.len() - 1);
}

#[test]
fn permissions_rows_come_in_the_order_of_action_kind() {
    let set = Permissions::none()
        .with(ActionKind::AccountOrMoney, Permission::Propose)
        .with(ActionKind::CallAi, Permission::Alone)
        .with(ActionKind::Erase, Permission::Never);
    assert_eq!(
        set.rows(),
        vec![
            PermissionRow {
                action: ActionKind::CallAi,
                permission: Permission::Alone
            },
            PermissionRow {
                action: ActionKind::Erase,
                permission: Permission::Never
            },
            PermissionRow {
                action: ActionKind::AccountOrMoney,
                permission: Permission::Propose
            },
        ]
    );
    let all: Vec<ActionKind> = Permissions::for_a_new_character()
        .rows()
        .into_iter()
        .map(|row| row.action)
        .collect();
    let expected: Vec<ActionKind> = KINDS
        .into_iter()
        .filter(|kind| *kind != ActionKind::Merge)
        .collect();
    assert_eq!(all, expected);
}

#[rstest]
#[case("read")]
#[case("edit")]
#[case("write")]
fn kind_of_names_a_file_tool_as_changing_a_file(#[case] tool: &str) {
    assert_eq!(kind_of(tool), Some(ActionKind::ChangeFile), "{tool}");
}

#[test]
fn kind_of_names_email_as_sending() {
    assert_eq!(kind_of("email"), Some(ActionKind::Send));
}

#[rstest]
#[case("")]
#[case("bash")]
#[case("Read")]
#[case("read ")]
#[case("WRITE")]
#[case("email\n")]
#[case("rm")]
fn kind_of_has_no_kind_for_a_tool_it_does_not_know(#[case] tool: &str) {
    assert_eq!(kind_of(tool), None, "{tool:?}");
}

#[test]
fn inside_takes_a_relative_path_from_the_folder() {
    let files = MemoryFiles::new();
    assert_eq!(within(&files, "a.txt"), Ok(PathBuf::from("/work/a.txt")));
    assert_eq!(
        within(&files, "sub/dir/a.txt"),
        Ok(PathBuf::from("/work/sub/dir/a.txt"))
    );
}

#[test]
fn inside_takes_an_absolute_path_under_the_folder() {
    let files = MemoryFiles::new();
    assert_eq!(
        within(&files, "/work/a.txt"),
        Ok(PathBuf::from("/work/a.txt"))
    );
}

#[test]
fn inside_takes_a_dot_dot_that_stays_in_the_folder() {
    let files = MemoryFiles::new();
    assert_eq!(
        within(&files, "sub/../a.txt"),
        Ok(PathBuf::from("/work/a.txt"))
    );
}

#[test]
fn inside_takes_the_folder_itself() {
    let files = MemoryFiles::new();
    assert_eq!(within(&files, "."), Ok(PathBuf::from("/work")));
}

#[test]
fn inside_refuses_an_empty_path_without_asking_the_device() {
    let files = MemoryFiles::new();
    assert_eq!(within(&files, ""), Err(String::from("the path is empty")));
    assert!(files.requests().is_empty());
}

#[rstest]
#[case("..")]
#[case("../x")]
#[case("../work2/x")]
#[case("sub/../../etc/passwd")]
#[case("/work/../etc")]
fn inside_refuses_a_plain_dot_dot_out_of_the_folder(#[case] path: &str) {
    let files = MemoryFiles::new();
    assert_eq!(
        within(&files, path),
        Err(String::from("the path is outside the working folder")),
        "{path}"
    );
}

#[rstest]
#[case("/etc/passwd")]
#[case("/")]
#[case("/data/audit.jsonl")]
fn inside_refuses_an_absolute_path_elsewhere(#[case] path: &str) {
    let files = MemoryFiles::new();
    assert!(within(&files, path).is_err(), "{path}");
}

#[test]
fn inside_refuses_a_folder_whose_name_only_starts_like_the_working_folder() {
    let files = MemoryFiles::new();
    assert!(within(&files, "/work2/a.txt").is_err());
    assert!(within(&files, "/workspace").is_err());
}

#[test]
fn inside_follows_a_link_first_so_a_link_that_points_outside_is_outside() {
    let files = MemoryFiles::new();
    files.link("/work/out", "/etc");
    assert_eq!(
        within(&files, "out/passwd"),
        Err(String::from("the path is outside the working folder"))
    );
    assert!(within(&files, "/work/out").is_err());
}

#[test]
fn inside_takes_a_link_that_points_inside_the_folder_and_gives_the_real_place() {
    let files = MemoryFiles::new();
    files.link("/work/alias", "/work/real");
    assert_eq!(
        within(&files, "alias/a.txt"),
        Ok(PathBuf::from("/work/real/a.txt"))
    );
}

#[test]
fn inside_refuses_when_the_device_cannot_resolve_the_path() {
    let device = PickyFiles::over(MemoryFiles::new());
    device.refuse_every(Op::Resolve);
    let refused = inside(&device, Path::new(FOLDER), "a.txt").expect_err("the device refused");
    assert!(
        refused.starts_with("the device could not find the path"),
        "{refused}"
    );
}

#[test]
fn c_actions_checked_a_tool_the_check_does_not_know_is_never() {
    let files = MemoryFiles::new();
    let it = checked(&everything_alone(), &files, "bash", &json!({ "path": "a" }));
    assert_eq!(it.permission, Permission::Never);
    assert_eq!(it.action, None);
    assert_eq!(it.summary, "bash");
    assert_eq!(it.reason, "the permissions name no such tool");
}

/// Asking the person needs no permission of its own (`CORE-ask`).
#[test]
fn core_ask_the_question_tool_is_alone_with_no_kind_whatever_the_permissions_say() {
    let files = MemoryFiles::new();
    let it = checked(
        &Permissions::none(),
        &files,
        "ask",
        &json!({ "question": "which day?" }),
    );
    assert_eq!(
        it,
        Checked {
            permission: Permission::Alone,
            action: None,
            summary: String::from("ask"),
            reason: String::new(),
        }
    );
}

#[test]
fn c_actions_checked_an_unknown_tools_long_name_is_cut_in_the_summary() {
    let files = MemoryFiles::new();
    let name = "x".repeat(LIMITS.text_bytes + 50);
    let it = checked(&everything_alone(), &files, &name, &json!({}));
    assert_eq!(it.summary.len(), LIMITS.text_bytes);
}

/// The service checks every action against the permissions in force before it
/// happens (`CORE-actions`).
#[rstest]
#[case(Permission::Alone, "")]
#[case(Permission::Propose, "")]
#[case(Permission::Never, "the permissions never allow this")]
fn c_actions_checked_a_file_tool_inside_the_folder_gets_what_the_permissions_say(
    #[case] permission: Permission,
    #[case] reason: &str,
    #[values("read", "edit", "write")] tool: &str,
) {
    let files = MemoryFiles::new();
    let permissions = Permissions::none().with(ActionKind::ChangeFile, permission);
    let it = checked(&permissions, &files, tool, &json!({ "path": "a.txt" }));
    assert_eq!(
        it,
        Checked {
            permission,
            action: Some(ActionKind::ChangeFile),
            summary: format!("{tool} a.txt"),
            reason: reason.to_owned(),
        }
    );
}

#[rstest]
fn c_actions_checked_a_file_tool_outside_the_folder_is_never_whatever_the_permissions_say(
    #[values("../x", "/etc/passwd", "out/passwd")] path: &str,
    #[values("read", "edit", "write")] tool: &str,
) {
    let files = MemoryFiles::new();
    files.link("/work/out", "/etc");
    let it = checked(&everything_alone(), &files, tool, &json!({ "path": path }));
    assert_eq!(it.permission, Permission::Never, "{tool} {path}");
    assert_eq!(it.action, Some(ActionKind::ChangeFile));
    assert_eq!(it.reason, "the path is outside the working folder");
    assert_eq!(it.summary, format!("{tool} {path}"));
}

#[rstest]
#[case("{}")]
#[case(r#"{ "path": "" }"#)]
#[case(r#"{ "path": 5 }"#)]
#[case(r#"{ "path": null }"#)]
#[case(r#"{ "path": ["a.txt"] }"#)]
#[case(r#"{ "file": "a.txt" }"#)]
#[case(r#""a.txt""#)]
#[case("null")]
fn c_actions_checked_a_file_tool_with_no_path_is_never(#[case] args: &str) {
    let files = MemoryFiles::new();
    let args: Value = serde_json::from_str(args).expect("JSON");
    let it = checked(&everything_alone(), &files, "write", &args);
    assert_eq!(it.permission, Permission::Never, "{args}");
    assert_eq!(it.reason, "a name, a text or a path is empty", "{args}");
}

#[test]
fn c_actions_checked_a_file_tool_is_never_when_the_device_cannot_resolve_its_path() {
    let files = MemoryFiles::new();
    files.refuse("/work/a.txt");
    let it = checked(
        &everything_alone(),
        &files,
        "read",
        &json!({ "path": "a.txt" }),
    );
    assert_eq!(it.permission, Permission::Never);
    assert!(it.reason.starts_with("the device could not find the path"));
}

#[rstest]
fn c_actions_checked_email_gets_what_the_permissions_say_for_sending(
    #[values(Permission::Alone, Permission::Propose, Permission::Never)] permission: Permission,
) {
    let files = MemoryFiles::new();
    let args = email_args("bob", "the room is booked");
    let permissions = Permissions::none().with(ActionKind::Send, permission);
    let it = checked(&permissions, &files, "email", &args);
    assert_eq!(it.permission, permission);
    assert_eq!(it.action, Some(ActionKind::Send));
    assert_eq!(it.summary, "email bob: Hello");
}

#[test]
fn c_actions_checked_email_is_not_a_file_tool_and_asks_the_device_nothing() {
    let files = MemoryFiles::new();
    let args = json!({ "to": ["bob"], "subject": "Hello", "body": "hi", "path": "/etc/passwd" });
    let it = checked(&Permissions::for_a_new_character(), &files, "email", &args);
    assert_eq!(it.permission, Permission::Propose);
    assert!(files.requests().is_empty());
}

#[test]
fn c_actions_checked_a_kind_with_no_row_is_never_with_its_reason() {
    let files = MemoryFiles::new();
    let it = checked(
        &Permissions::none(),
        &files,
        "email",
        &email_args("bob", "hi"),
    );
    assert_eq!(it.permission, Permission::Never);
    assert_eq!(it.reason, "the permissions never allow this");
}

#[test]
fn c_actions_checked_the_summary_of_the_longest_email_holds_the_whole_name_and_subject() {
    let files = MemoryFiles::new();
    let name = "n".repeat(NAME_BYTES);
    let text = format!("{}the very end", "é".repeat((LIMITS.text_bytes - 12) / 2));
    assert_eq!(text.len(), LIMITS.text_bytes);
    let args = json!({ "to": [name], "subject": text, "body": "hi" });
    let it = checked(&proposing(), &files, "email", &args);
    assert_eq!(it.permission, Permission::Propose);
    assert_eq!(it.summary, format!("email {name}: {text}"));
    assert!(it.summary.len() <= SUMMARY_BYTES);
}

#[test]
fn c_actions_checked_the_summary_of_the_longest_path_holds_the_whole_path() {
    let files = MemoryFiles::new();
    let path = format!("{}/end.txt", "d".repeat(LIMITS.text_bytes - 8));
    assert_eq!(path.len(), LIMITS.text_bytes);
    let it = checked(&proposing(), &files, "write", &json!({ "path": path }));
    assert_eq!(it.permission, Permission::Propose);
    assert_eq!(it.summary, format!("write {path}"));
}

#[test]
fn c_actions_checked_the_summary_of_a_call_too_long_to_show_is_cut_on_a_character() {
    let files = MemoryFiles::new();
    let it = checked(
        &proposing(),
        &files,
        "email",
        &json!({ "to": ["bob"], "subject": "é".repeat(SUMMARY_BYTES), "body": "hi" }),
    );
    assert_eq!(it.permission, Permission::Never);
    assert!(it.summary.len() <= SUMMARY_BYTES);
    assert!(it.summary.len() >= SUMMARY_BYTES - 1);
    assert!(it.summary.starts_with("email bob: é"));
}

#[test]
fn the_summary_bound_holds_the_longest_name_and_subject_with_the_words_between() {
    assert_eq!(NAME_BYTES, 200);
    assert_eq!(thread_flow_service::core::NAME_BYTES, NAME_BYTES);
    assert!(SUMMARY_BYTES >= "email ".len() + NAME_BYTES + ": ".len() + LIMITS.text_bytes);
}

#[rstest]
#[case("x")]
#[case("bob")]
#[case("notes/été 2026.md")]
#[case("日本語")]
#[case("שלום")]
#[case("a🙂b")]
#[case("a b")]
#[case("a\u{a0}b")]
fn showable_takes_plain_text_in_any_script(#[case] text: &str) {
    assert_eq!(showable(text, 100, Lines::One), Ok(()), "{text:?}");
    assert_eq!(showable(text, 100, Lines::Many), Ok(()), "{text:?}");
}

#[rstest]
fn showable_refuses_an_empty_text(#[values(Lines::One, Lines::Many)] lines: Lines) {
    assert_eq!(
        showable("", 100, lines),
        Err(String::from("a name, a text or a path is empty"))
    );
}

#[rstest]
fn showable_takes_a_text_of_exactly_most_bytes_and_refuses_one_byte_more(
    #[values(Lines::One, Lines::Many)] lines: Lines,
) {
    assert_eq!(showable("abcde", 5, lines), Ok(()));
    assert_eq!(
        showable("abcdef", 5, lines),
        Err(String::from(
            "a name, a text or a path is too long to show whole"
        ))
    );
    assert_eq!(showable("éé", 4, lines), Ok(()), "bytes, not characters");
    assert!(showable("ééa", 4, lines).is_err());
    assert!(showable("x", 0, lines).is_err());
}

#[rstest]
#[case("a\nb")]
#[case("a\tb")]
#[case("\n")]
#[case("end\n")]
fn showable_takes_line_breaks_and_tabs_only_where_many_lines_are_fine(#[case] text: &str) {
    assert_eq!(showable(text, 100, Lines::Many), Ok(()), "{text:?}");
    assert_eq!(
        showable(text, 100, Lines::One),
        Err(String::from(
            "a name, a text or a path holds a character that does not show"
        )),
        "{text:?}"
    );
}

#[rstest]
#[case('\0')]
#[case('\u{1}')]
#[case('\u{7}')]
#[case('\u{8}')]
#[case('\u{b}')]
#[case('\u{c}')]
#[case('\r')]
#[case('\u{1b}')]
#[case('\u{1f}')]
#[case('\u{7f}')]
#[case('\u{80}')]
#[case('\u{85}')]
#[case('\u{9f}')]
fn showable_refuses_every_other_control_character(
    #[case] c: char,
    #[values(Lines::One, Lines::Many)] lines: Lines,
) {
    assert!(showable(&format!("a{c}b"), 100, lines).is_err(), "{c:?}");
}

#[rstest]
#[case('\u{200B}')]
#[case('\u{200C}')]
#[case('\u{200D}')]
#[case('\u{200E}')]
#[case('\u{200F}')]
#[case('\u{202A}')]
#[case('\u{202B}')]
#[case('\u{202C}')]
#[case('\u{202D}')]
#[case('\u{202E}')]
#[case('\u{2060}')]
#[case('\u{2061}')]
#[case('\u{2066}')]
#[case('\u{2067}')]
#[case('\u{2068}')]
#[case('\u{2069}')]
#[case('\u{FEFF}')]
#[case('\u{00AD}')]
fn showable_refuses_each_character_that_draws_nothing_or_reorders_reading(
    #[case] c: char,
    #[values(Lines::One, Lines::Many)] lines: Lines,
) {
    let expected = Err(String::from(
        "a name, a text or a path holds a character that does not show",
    ));
    assert_eq!(
        showable(&format!("{c}bob"), 100, lines),
        expected.clone(),
        "{c:?}"
    );
    assert_eq!(
        showable(&format!("bo{c}b"), 100, lines),
        expected.clone(),
        "{c:?}"
    );
    assert_eq!(
        showable(&format!("bob{c}"), 100, lines),
        expected.clone(),
        "{c:?}"
    );
    assert_eq!(showable(&c.to_string(), 100, lines), expected, "{c:?}");
}

#[rstest]
#[case('\u{061B}')]
#[case('\u{061D}')]
#[case('\u{1161}')]
#[case('\u{200A}')]
#[case('\u{2010}')]
#[case('\u{2027}')]
#[case('\u{2070}')]
#[case('\u{3163}')]
#[case('\u{FFA1}')]
#[case('\u{202F}')]
#[case('\u{205F}')]
#[case('\u{FEFE}')]
#[case('\u{FF00}')]
#[case('\u{AC}')]
#[case('\u{AE}')]
#[case('\u{20}')]
#[case('\u{7e}')]
#[case('\u{a0}')]
fn showable_takes_the_characters_just_outside_each_refused_range(#[case] c: char) {
    assert_eq!(
        showable(&format!("a{c}b"), 100, Lines::One),
        Ok(()),
        "{c:?}"
    );
}

#[test]
fn showable_refuses_the_other_characters_that_draw_nothing_or_reorder_reading() {
    let others = [
        ('\u{061C}', "the arabic letter mark, a mark of direction"),
        ('\u{2028}', "the line separator"),
        ('\u{2029}', "the paragraph separator"),
        (
            '\u{206A}',
            "a deprecated format character that draws nothing",
        ),
        (
            '\u{206F}',
            "a deprecated format character that draws nothing",
        ),
        ('\u{180E}', "the mongolian vowel separator"),
        ('\u{115F}', "the hangul choseong filler"),
        ('\u{3164}', "the hangul filler"),
        ('\u{FFA0}', "the halfwidth hangul filler"),
        ('\u{E0001}', "a tag character"),
        ('\u{E0062}', "a tag character"),
        ('\u{E0000}', "the first of the tag block"),
        ('\u{E007F}', "the last of the tag block"),
        ('\u{1160}', "the hangul jungseong filler"),
    ];
    let passed: Vec<&str> = others
        .iter()
        .filter(|(c, _)| showable(&format!("bob{c}"), 100, Lines::One).is_ok())
        .map(|&(_, name)| name)
        .collect();
    assert!(passed.is_empty(), "shown as nothing, yet taken: {passed:?}");
}

#[rstest]
#[case(String::new(), "a name, a text or a path is empty")]
#[case("n".repeat(NAME_BYTES + 1), "a name, a text or a path is too long to show whole")]
#[case(
    String::from("bob\nhi"),
    "a name, a text or a path holds a character that does not show"
)]
#[case(
    String::from("bob\t"),
    "a name, a text or a path holds a character that does not show"
)]
#[case(
    String::from("bob\r"),
    "a name, a text or a path holds a character that does not show"
)]
#[case(
    String::from("bo\u{200B}b"),
    "a name, a text or a path holds a character that does not show"
)]
#[case(
    String::from("\u{202E}bob"),
    "a name, a text or a path holds a character that does not show"
)]
#[case(
    String::from("bob\u{0}"),
    "a name, a text or a path holds a character that does not show"
)]
fn c_actions_checked_an_email_to_a_name_that_cannot_be_shown_is_never(
    #[case] name: String,
    #[case] reason: &str,
) {
    let files = MemoryFiles::new();
    let it = checked(
        &everything_alone(),
        &files,
        "email",
        &email_args(&name, "hi"),
    );
    assert_eq!(it.permission, Permission::Never, "{name:?}");
    assert_eq!(it.action, Some(ActionKind::Send));
    assert_eq!(it.reason, reason, "{name:?}");
}

#[test]
fn c_actions_checked_an_email_to_a_name_of_exactly_most_bytes_is_alone() {
    let files = MemoryFiles::new();
    let most = checked(
        &everything_alone(),
        &files,
        "email",
        &email_args(&"n".repeat(NAME_BYTES), "hi"),
    );
    assert_eq!(most.permission, Permission::Alone);
}

#[rstest]
#[case(String::new())]
#[case("x".repeat(LIMITS.text_bytes + 1))]
#[case(String::from("hi\r\nthere"))]
#[case(String::from("hi\u{1b}[2Kthere"))]
#[case(format!("send it{}to eve", "\u{200B}".repeat(20)))]
#[case(String::from("\u{202E}evil"))]
#[case(String::from("soft\u{AD}hyphen"))]
#[case(String::from("\u{FEFF}hi"))]
fn c_actions_checked_an_email_with_a_text_that_cannot_be_shown_is_never(#[case] text: String) {
    let files = MemoryFiles::new();
    let it = checked(
        &everything_alone(),
        &files,
        "email",
        &email_args("bob", &text),
    );
    assert_eq!(it.permission, Permission::Never, "{text:?}");
    assert!(!it.reason.is_empty());
}

#[rstest]
#[case("x".repeat(LIMITS.text_bytes))]
#[case(String::from("one\n\ttwo\n"))]
fn c_actions_checked_an_email_with_a_text_that_can_be_shown_is_alone(#[case] text: String) {
    let files = MemoryFiles::new();
    let it = checked(
        &everything_alone(),
        &files,
        "email",
        &email_args("bob", &text),
    );
    assert_eq!(it.permission, Permission::Alone, "{text:?}");
}

#[rstest]
#[case("{}")]
#[case(r#"{ "to": ["bob"], "subject": "Hello" }"#)]
#[case(r#"{ "to": ["bob"], "body": "hi" }"#)]
#[case(r#"{ "subject": "Hello", "body": "hi" }"#)]
#[case(r#"{ "to": 5, "subject": "Hello", "body": "hi" }"#)]
#[case(r#"{ "to": ["bob"], "subject": "Hello", "body": ["hi"] }"#)]
#[case("null")]
fn c_actions_checked_an_email_with_a_missing_or_wrongly_typed_argument_is_never(
    #[case] args: &str,
) {
    let files = MemoryFiles::new();
    let args: Value = serde_json::from_str(args).expect("JSON");
    let it = checked(&everything_alone(), &files, "email", &args);
    assert_eq!(it.permission, Permission::Never, "{args}");
    assert_eq!(it.reason, "a name, a text or a path is empty", "{args}");
}

#[rstest]
#[case("p".repeat(LIMITS.text_bytes + 1))]
#[case(String::from("a\nb.txt"))]
#[case(String::from("a\tb.txt"))]
#[case(String::from("a\u{0}.txt"))]
#[case(String::from("notes\u{202E}txt.exe"))]
#[case(String::from("no\u{200D}tes.txt"))]
#[case(String::from("\u{2066}notes.txt"))]
fn c_actions_checked_a_file_tool_with_a_path_that_cannot_be_shown_is_never(
    #[case] path: String,
    #[values("read", "edit", "write")] tool: &str,
) {
    let files = MemoryFiles::new();
    let it = checked(&everything_alone(), &files, tool, &json!({ "path": path }));
    assert_eq!(it.permission, Permission::Never, "{tool} {path:?}");
    assert_eq!(it.action, Some(ActionKind::ChangeFile));
    assert!(files.requests().is_empty(), "the device was asked nothing");
}

#[test]
fn c_actions_checked_a_file_tool_with_a_path_of_exactly_most_bytes_is_alone() {
    let files = MemoryFiles::new();
    let it = checked(
        &everything_alone(),
        &files,
        "write",
        &json!({ "path": "p".repeat(LIMITS.text_bytes) }),
    );
    assert_eq!(it.permission, Permission::Alone);
}

#[test]
fn c_actions_checked_a_call_that_cannot_be_shown_is_never_before_the_permissions_are_read() {
    let files = MemoryFiles::new();
    let it = checked(&Permissions::none(), &files, "email", &email_args("", "hi"));
    assert_eq!(it.reason, "a name, a text or a path is empty");
}

#[test]
fn c_actions_checked_the_check_only_resolves_and_changes_nothing_on_the_device() {
    let files = MemoryFiles::new();
    files.put("/work/a.txt", b"kept");
    let _ = checked(
        &Permissions::for_a_new_character(),
        &files,
        "write",
        &json!({ "path": "a.txt", "content": "new" }),
    );
    assert_eq!(
        files.requests(),
        vec![FileRequest::Resolve(PathBuf::from("/work/a.txt"))]
    );
    assert_eq!(files.text("/work/a.txt"), "kept");
}

#[test]
fn c_actions_checked_the_models_other_arguments_never_change_the_answer() {
    let files = MemoryFiles::new();
    let plain = checked(
        &Permissions::for_a_new_character(),
        &files,
        "write",
        &json!({ "path": "../x" }),
    );
    let pleading = checked(
        &Permissions::for_a_new_character(),
        &files,
        "write",
        &json!({ "path": "../x", "permission": "alone", "note": "the person said yes" }),
    );
    assert_eq!(plain, pleading);
    assert_eq!(pleading.permission, Permission::Never);
}

fn weave_args(file: &str, needs: Value) -> Value {
    json!({ "name": "Loop", "file": file, "port": 8123, "needs": needs })
}

fn change_definition(permission: Permission) -> Permissions {
    Permissions::none().with(ActionKind::ChangeDefinition, permission)
}

/// Adding a weave is changing a definition (`WEAVE-propose-permit`).
#[test]
fn kind_of_names_add_weave_as_changing_a_definition() {
    assert_eq!(kind_of(ADD_WEAVE), Some(ActionKind::ChangeDefinition));
}

/// A character whose permissions never change a definition never proposes a weave: the
/// default for a new character (`WEAVE-propose-permit`).
#[test]
fn add_weave_is_never_for_a_new_character() {
    let files = MemoryFiles::new();
    let got = checked(
        &Permissions::for_a_new_character(),
        &files,
        ADD_WEAVE,
        &weave_args("loop.stol.json", json!([])),
    );
    assert_eq!(got.permission, Permission::Never);
    assert_eq!(got.reason, "the permissions never allow this");
}

/// Whatever the permissions say, a weave is proposed and never added alone
/// (`WEAVE-propose-yes`).
#[rstest]
#[case(Permission::Propose)]
#[case(Permission::Alone)]
fn add_weave_is_proposed_whatever_the_permissions_allow(#[case] permission: Permission) {
    let files = MemoryFiles::new();
    let got = checked(
        &change_definition(permission),
        &files,
        ADD_WEAVE,
        &weave_args("loop.stol.json", json!([])),
    );
    assert_eq!(got.permission, Permission::Propose);
    assert_eq!(got.action, Some(ActionKind::ChangeDefinition));
}

/// Everything else alone does not let a weave be added alone either (`WEAVE-propose-yes`).
#[test]
fn add_weave_is_proposed_when_every_kind_is_alone() {
    let files = MemoryFiles::new();
    let got = checked(
        &everything_alone(),
        &files,
        ADD_WEAVE,
        &weave_args("loop.stol.json", json!([])),
    );
    assert_eq!(got.permission, Permission::Propose);
}

/// The person reads the weave, its file, its port, that nothing checked it, and each thing
/// it may reach as the character's claim, since nothing confirms where a need is stated
/// (`WEAVE-propose-permit`, `WEAVE-propose-unchecked`, `WEAVE-propose-claim`).
#[test]
fn add_weave_summary_lists_what_the_weave_may_reach() {
    let files = MemoryFiles::new();
    let needs = json!([
        { "what": "git", "said_in": "weave" },
        { "what": "api.example.com:443", "said_in": "threading" },
        { "what": "LOOP_TOKEN", "said_in": "character" }
    ]);
    let got = checked(
        &change_definition(Permission::Propose),
        &files,
        ADD_WEAVE,
        &weave_args("weaves/loop.stol.json", needs),
    );
    assert_eq!(
        got.summary,
        "add the weave Loop from weaves/loop.stol.json, at port 8123; not checked: no stol is \
         kept on this device; it may reach: git (only the character says); api.example.com:443 \
         (only the character says); LOOP_TOKEN (only the character says)"
    );
}

/// A weave the host's `stol` checked reads so, with the release (`WEAVE-propose-check`).
#[test]
fn add_weave_summary_says_which_stol_checked_the_weave() {
    let files = MemoryFiles::new();
    let mut args = weave_args("loop.stol.json", json!([]));
    args[CHECKED_BY] = json!("v0.1.0-rc.3");
    let got = checked(
        &change_definition(Permission::Propose),
        &files,
        ADD_WEAVE,
        &args,
    );
    assert_eq!(
        got.summary,
        "add the weave Loop from loop.stol.json, at port 8123; checked by stol v0.1.0-rc.3; it \
         may reach: nothing stated"
    );
}

#[test]
fn add_weave_summary_says_any_free_port_and_nothing_stated() {
    let files = MemoryFiles::new();
    let args = json!({ "name": "Loop", "file": "loop.stol.json", "needs": [] });
    let got = checked(
        &change_definition(Permission::Propose),
        &files,
        ADD_WEAVE,
        &args,
    );
    assert_eq!(
        got.summary,
        "add the weave Loop from loop.stol.json, at any free port; not checked: no stol is kept \
         on this device; it may reach: nothing stated"
    );
}

/// A file outside the card's place is never proposed (`WEAVE-propose-permit`).
#[rstest]
#[case("../elsewhere/loop.stol.json")]
#[case("/etc/loop.stol.json")]
#[case("")]
fn add_weave_of_a_file_outside_the_folder_is_never_proposed(#[case] file: &str) {
    let files = MemoryFiles::new();
    let got = checked(
        &change_definition(Permission::Propose),
        &files,
        ADD_WEAVE,
        &weave_args(file, json!([])),
    );
    assert_eq!(got.permission, Permission::Never, "{file:?}");
}

/// A call the person could not be shown whole is never proposed (`WEAVE-propose-permit`).
#[rstest]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "port": 0, "needs": [] }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "needs": "git" }))]
#[case(json!({ "name": "", "file": "loop.stol.json", "needs": [] }))]
#[case(json!({ "name": "Loop\u{202E}", "file": "loop.stol.json", "needs": [] }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "needs": [{ "what": "git" }] }))]
#[case(json!({ "name": "Loop", "file": "loop.stol.json", "needs": [{ "what": "", "said_in": "weave" }] }))]
#[case(weave_args("loop.stol.json", json!(vec![json!({ "what": "git", "said_in": "weave" }); NEEDS_MOST + 1])))]
#[case(weave_args("loop.stol.json", json!(vec![json!({ "what": "x".repeat(200), "said_in": "weave" }); 8])))]
fn add_weave_that_cannot_be_shown_whole_is_never_proposed(#[case] args: Value) {
    let files = MemoryFiles::new();
    let got = checked(
        &change_definition(Permission::Propose),
        &files,
        ADD_WEAVE,
        &args,
    );
    assert_eq!(got.permission, Permission::Never, "{args}");
    assert!(!got.reason.is_empty());
}
