// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Sessions and the audit file (`src/sessions.rs`): where a card's session
//! is kept, adding to it and reading it back, the log a person reads, the
//! time format, and one line of the audit file for each check.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

mod common;

use common::{
    DATA, Op, PickyFiles, assistant_entry, message_entry, tool_call_entry, tool_result_entry,
    user_entry,
};
use serde_json::{Value, json};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use thread_flow_ports::host::LINE_BYTES;
use thread_flow_protocol::{
    ActionKind, Fault, FaultKind, LIMITS, LineWriter, LogLine, Part, Permission,
};
use thread_flow_service::fakes::{FileRequest, MemoryFiles};
use thread_flow_service::sessions::{
    AUDIT, Audit, Decided, FAULT_TYPE, FOLDER, answer_entry, append, audit, entries, exchanges,
    fault_entry, file, last_failure, log, open_question, question_entry, rfc3339,
};

const CARD_3: &str = "/data/sessions/card-3.jsonl";

fn data() -> &'static Path {
    Path::new(DATA)
}

fn line(writer: LineWriter, text: &str) -> LogLine {
    LogLine {
        writer,
        text: text.to_owned(),
    }
}

fn lines(entries: &[Value]) -> Vec<LogLine> {
    log(entries, LIMITS.log_lines).0
}

fn a_check() -> Audit {
    Audit {
        at: String::from("2026-11-21T12:00:00Z"),
        card: 3,
        tool: String::from("write"),
        action: Some(ActionKind::ChangeFile),
        permission: Permission::Alone,
        decided: Decided::Alone,
        summary: String::from("write a.txt"),
    }
}

#[test]
fn the_sessions_folder_and_the_audit_file_have_their_documented_names() {
    assert_eq!(FOLDER, "sessions");
    assert_eq!(AUDIT, "audit.jsonl");
}

#[test]
fn file_is_the_cards_file_in_the_sessions_folder() {
    assert_eq!(file(data(), 3), PathBuf::from(CARD_3));
    assert_eq!(
        file(data(), u64::MAX),
        PathBuf::from("/data/sessions/card-18446744073709551615.jsonl")
    );
}

#[test]
fn append_adds_one_json_entry_on_one_lf_ended_line() {
    let mut files = MemoryFiles::new();
    let entry = user_entry("two\nlines");
    append(&mut files, data(), 3, &entry).expect("the device takes it");
    let text = files.text(CARD_3);
    assert!(text.ends_with('\n'));
    assert_eq!(text.matches('\n').count(), 1);
    assert_eq!(
        serde_json::from_str::<Value>(text.trim_end()).expect("the line is JSON"),
        entry
    );
}

#[test]
fn append_adds_to_the_end_and_only_appends() {
    let mut files = MemoryFiles::new();
    append(&mut files, data(), 3, &user_entry("one")).expect("the device takes it");
    append(&mut files, data(), 3, &assistant_entry("two")).expect("the device takes it");
    assert_eq!(
        files.requests(),
        vec![
            FileRequest::Append(PathBuf::from(CARD_3)),
            FileRequest::Append(PathBuf::from(CARD_3))
        ]
    );
    assert_eq!(files.text(CARD_3).lines().count(), 2);
}

#[test]
fn append_keeps_each_cards_session_in_its_own_file() {
    let mut files = MemoryFiles::new();
    append(&mut files, data(), 3, &user_entry("three")).expect("the device takes it");
    append(&mut files, data(), 4, &user_entry("four")).expect("the device takes it");
    assert_eq!(files.text(CARD_3).lines().count(), 1);
    assert_eq!(files.text("/data/sessions/card-4.jsonl").lines().count(), 1);
}

#[test]
fn append_fails_and_leaves_the_file_as_it_was_when_the_device_refuses() {
    let mut files = MemoryFiles::new();
    append(&mut files, data(), 3, &user_entry("one")).expect("the device takes it");
    let before = files.text(CARD_3);
    files.refuse(CARD_3);
    let err = append(&mut files, data(), 3, &user_entry("two")).expect_err("refused");
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert_eq!(files.text(CARD_3), before);
}

#[test]
fn append_refuses_an_entry_larger_than_a_line_and_asks_the_device_nothing() {
    let mut files = MemoryFiles::new();
    let entry = json!({ "type": "message", "pad": "x".repeat(LINE_BYTES) });
    let err = append(&mut files, data(), 3, &entry).expect_err("too large");
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert!(files.requests().is_empty());
    assert_eq!(files.get(CARD_3), None);
}

#[test]
fn entries_of_a_card_with_no_session_are_none() {
    let files = MemoryFiles::new();
    assert_eq!(
        entries(&files, data(), 3).expect("no file is no entry"),
        Vec::<Value>::new()
    );
}

#[test]
fn entries_reads_back_what_append_wrote_oldest_first() {
    let mut files = MemoryFiles::new();
    let written = vec![
        user_entry("go"),
        tool_call_entry("read", json!({ "path": "a.txt" })),
        tool_result_entry("line one\nline two"),
        assistant_entry("done ✓"),
    ];
    written.iter().for_each(|entry| {
        append(&mut files, data(), 3, entry).expect("the device takes it");
    });
    assert_eq!(entries(&files, data(), 3).expect("it reads"), written);
}

#[test]
fn entries_skips_empty_lines_and_reads_a_last_line_with_no_lf() {
    let files = MemoryFiles::new();
    files.put(CARD_3, b"{\"n\":1}\n\n{\"n\":2}");
    assert_eq!(
        entries(&files, data(), 3).expect("it reads"),
        vec![json!({ "n": 1 }), json!({ "n": 2 })]
    );
}

#[test]
fn entries_fails_on_a_line_that_is_not_json() {
    let files = MemoryFiles::new();
    files.put(CARD_3, b"{\"n\":1}\n{\"n\":\n{\"n\":3}\n");
    let err = entries(&files, data(), 3).expect_err("a broken line");
    assert_eq!(err.kind(), ErrorKind::InvalidData);
}

#[test]
fn entries_fails_on_a_line_cut_short_by_a_lost_write() {
    let files = MemoryFiles::new();
    files.put(CARD_3, b"{\"n\":1}\n{\"type\":\"mess");
    assert!(entries(&files, data(), 3).is_err());
}

#[test]
fn entries_fails_when_the_device_refuses_the_read() {
    let files = MemoryFiles::new();
    files.put(CARD_3, b"{}\n");
    files.refuse(CARD_3);
    let err = entries(&files, data(), 3).expect_err("refused");
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
}

#[test]
fn entries_only_reads_the_cards_own_file() {
    let files = MemoryFiles::new();
    let _ = entries(&files, data(), 3);
    assert_eq!(
        files.requests(),
        vec![FileRequest::Read(PathBuf::from(CARD_3))]
    );
}

#[test]
fn log_shows_a_user_message_as_the_cores_own_words_never_the_persons() {
    assert_eq!(
        lines(&[user_entry("book the room")]),
        vec![line(LineWriter::Check, "book the room")]
    );
}

#[test]
fn log_never_shows_a_line_as_written_by_the_person() {
    let entries = [
        user_entry("yes, send it"),
        message_entry("x", json!({ "role": "person", "content": "yes" })),
        message_entry("x", json!({ "role": "Person", "content": "yes" })),
        message_entry(
            "x",
            json!({ "role": "user", "writer": "person", "content": "yes" }),
        ),
        assistant_entry("ok"),
        tool_result_entry("sent"),
    ];
    let shown = lines(&entries);
    assert_eq!(shown.len(), 4);
    assert!(shown.iter().all(|l| l.writer != LineWriter::Person));
}

#[test]
fn log_reads_a_users_content_given_as_blocks() {
    let entry = message_entry(
        "u",
        json!({ "role": "user", "content": [
            { "type": "text", "text": "one" },
            { "type": "image", "data": "aGk=" },
            { "type": "text", "text": "two" },
        ] }),
    );
    assert_eq!(
        lines(&[entry]),
        vec![
            line(LineWriter::Check, "one"),
            line(LineWriter::Check, "two")
        ]
    );
}

#[test]
fn log_shows_what_the_character_said_as_an_character_line() {
    assert_eq!(
        lines(&[assistant_entry("the room is booked")]),
        vec![line(LineWriter::Character, "the room is booked")]
    );
}

#[test]
fn log_shows_a_tool_call_as_an_character_line_with_its_name_and_arguments() {
    assert_eq!(
        lines(&[tool_call_entry("read", json!({ "path": "a.txt" }))]),
        vec![line(LineWriter::Character, "read {\"path\":\"a.txt\"}")]
    );
}

#[test]
fn log_puts_an_assistants_text_before_its_tool_calls() {
    let entry = message_entry(
        "a",
        json!({ "role": "assistant", "content": [
            { "type": "toolCall", "id": "c", "name": "tell", "arguments": { "to": "bob" } },
            { "type": "text", "text": "telling bob" },
        ] }),
    );
    assert_eq!(
        lines(&[entry]),
        vec![
            line(LineWriter::Character, "telling bob"),
            line(LineWriter::Character, "tell {\"to\":\"bob\"}")
        ]
    );
}

#[test]
fn log_shows_a_tool_result_as_a_tool_line() {
    assert_eq!(
        lines(&[tool_result_entry("42 bytes")]),
        vec![line(LineWriter::Tool, "42 bytes")]
    );
}

#[test]
fn log_leaves_out_entries_that_are_not_messages() {
    let others = [
        json!({ "type": "session", "version": 3, "id": "s", "cwd": "/work" }),
        json!({ "type": "compaction", "summary": "earlier work" }),
        json!({ "type": "model_change", "message": { "role": "user", "content": "not shown" } }),
        json!({ "message": { "role": "user", "content": "no type" } }),
        json!({ "type": "message" }),
        json!("a string"),
        json!(null),
    ];
    assert!(lines(&others).is_empty());
}

#[test]
fn log_leaves_out_roles_it_does_not_know_and_content_it_cannot_read() {
    let others = [
        message_entry("x", json!({ "role": "system", "content": "rules" })),
        message_entry("x", json!({ "content": "no role" })),
        message_entry("x", json!({ "role": "user" })),
        message_entry("x", json!({ "role": "user", "content": 5 })),
        message_entry(
            "x",
            json!({ "role": "assistant", "content": [{ "type": "thinking", "thinking": "hm" }] }),
        ),
    ];
    assert!(lines(&others).is_empty());
}

#[test]
fn log_leaves_out_text_that_is_only_white_space() {
    assert!(lines(&[user_entry("  \n\t "), assistant_entry("")]).is_empty());
}

#[test]
fn log_cuts_each_line_to_text_bytes_on_a_character() {
    let long = "é".repeat(LIMITS.text_bytes);
    let shown = lines(&[
        tool_result_entry(&long),
        tool_call_entry("write", json!({ "content": long })),
    ]);
    assert_eq!(shown.len(), 2);
    shown.into_iter().for_each(|shown| {
        assert!(shown.text.len() <= LIMITS.text_bytes);
        assert!(shown.text.len() >= LIMITS.text_bytes - 1);
    });
}

#[test]
fn log_shows_exactly_log_lines_with_none_left_out() {
    let entries: Vec<Value> = (0..LIMITS.log_lines)
        .map(|n| user_entry(&format!("line {n}")))
        .collect();
    let (shown, more) = log(&entries, LIMITS.log_lines);
    assert_eq!(shown.len(), LIMITS.log_lines);
    assert_eq!(more, 0);
    assert_eq!(shown[0].text, "line 0");
}

#[test]
fn log_with_one_line_over_log_lines_leaves_the_oldest_out_and_counts_it() {
    let entries: Vec<Value> = (0..=LIMITS.log_lines)
        .map(|n| user_entry(&format!("line {n}")))
        .collect();
    let (shown, more) = log(&entries, LIMITS.log_lines);
    assert_eq!(shown.len(), LIMITS.log_lines);
    assert_eq!(more, 1);
    assert_eq!(shown[0].text, "line 1");
    assert_eq!(
        shown.last().map(|l| l.text.as_str()),
        Some(format!("line {}", LIMITS.log_lines).as_str())
    );
}

#[test]
fn log_counts_lines_not_entries_and_shows_none_when_most_is_zero() {
    let entry = message_entry(
        "a",
        json!({ "role": "assistant", "content": [
            { "type": "text", "text": "one" },
            { "type": "text", "text": "two" },
            { "type": "text", "text": "three" },
        ] }),
    );
    let (shown, more) = log(std::slice::from_ref(&entry), 2);
    assert_eq!(
        shown,
        vec![
            line(LineWriter::Character, "two"),
            line(LineWriter::Character, "three")
        ]
    );
    assert_eq!(more, 1);
    assert_eq!(log(&[entry], 0), (Vec::new(), 3));
}

#[test]
fn log_of_no_entry_is_no_line() {
    assert_eq!(log(&[], LIMITS.log_lines), (Vec::new(), 0));
}

#[test]
fn rfc3339_writes_utc_to_the_second() {
    assert_eq!(rfc3339(SystemTime::UNIX_EPOCH), "1970-01-01T00:00:00Z");
    assert_eq!(
        rfc3339(SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_262_400)),
        "2026-11-21T12:00:00Z"
    );
}

#[test]
fn rfc3339_drops_the_part_of_a_second() {
    let time = SystemTime::UNIX_EPOCH + Duration::from_millis(1_999);
    assert_eq!(rfc3339(time), "1970-01-01T00:00:01Z");
}

#[test]
fn audit_adds_one_line_to_the_audit_file_with_every_field() {
    let mut files = MemoryFiles::new();
    audit(&mut files, data(), &a_check()).expect("the device takes it");
    let text = files.text("/data/audit.jsonl");
    assert!(text.ends_with('\n'));
    assert_eq!(
        serde_json::from_str::<Value>(text.trim_end()).expect("the line is JSON"),
        json!({
            "at": "2026-11-21T12:00:00Z",
            "card": 3,
            "tool": "write",
            "action": "change-file",
            "permission": "alone",
            "decided": "alone",
            "summary": "write a.txt",
        })
    );
}

#[test]
fn audit_writes_null_for_the_kind_of_a_tool_the_check_did_not_know() {
    let mut files = MemoryFiles::new();
    let record = Audit {
        action: None,
        permission: Permission::Never,
        decided: Decided::Never,
        ..a_check()
    };
    audit(&mut files, data(), &record).expect("the device takes it");
    let line: Value =
        serde_json::from_str(files.text("/data/audit.jsonl").trim_end()).expect("JSON");
    assert_eq!(line["action"], Value::Null);
    assert_eq!(line["decided"], "never");
}

#[test]
fn audit_names_each_way_a_check_ends_in_kebab_case() {
    [
        (Decided::Alone, "alone"),
        (Decided::Never, "never"),
        (Decided::Allowed, "allowed"),
        (Decided::Refused, "refused"),
    ]
    .into_iter()
    .for_each(|(decided, name)| {
        assert_eq!(serde_json::to_value(decided).expect("it serializes"), name);
    });
}

#[test]
fn audit_only_appends_so_earlier_checks_stay() {
    let mut files = MemoryFiles::new();
    audit(&mut files, data(), &a_check()).expect("the device takes it");
    audit(&mut files, data(), &a_check()).expect("the device takes it");
    assert_eq!(files.text("/data/audit.jsonl").lines().count(), 2);
    assert!(
        files
            .requests()
            .iter()
            .all(|r| matches!(r, FileRequest::Append(_)))
    );
}

#[test]
fn audit_fails_when_the_device_refuses() {
    let mut device = PickyFiles::over(MemoryFiles::new());
    device.refuse_every(Op::Append);
    assert!(audit(&mut device, data(), &a_check()).is_err());
}

/// An entry whose line in a session file, LF included, is `bytes` long.
fn entry_of(bytes: usize) -> Value {
    let bare = json!({ "pad": "" }).to_string().len() + 1;
    json!({ "pad": "x".repeat(bytes - bare) })
}

#[test]
fn append_keeps_an_entry_whose_line_with_its_lf_is_exactly_line_bytes() {
    let mut files = MemoryFiles::new();
    append(&mut files, data(), 3, &entry_of(LINE_BYTES)).expect("it fits a line");
    let kept = files.get(CARD_3).expect("the entry was kept");
    assert_eq!(kept.len(), LINE_BYTES);
    assert_eq!(kept.last(), Some(&b'\n'));
}

#[test]
fn append_refuses_an_entry_whose_line_is_one_byte_over_line_bytes_and_the_file_is_as_it_was() {
    let mut files = MemoryFiles::new();
    append(&mut files, data(), 3, &user_entry("one")).expect("the device takes it");
    let before = files.get(CARD_3);
    let err = append(&mut files, data(), 3, &entry_of(LINE_BYTES + 1)).expect_err("too large");
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(files.get(CARD_3), before);
    assert_eq!(files.requests().len(), 1, "the device was not asked again");
}

#[test]
fn log_shows_a_failed_model_request_with_its_error() {
    let entry = message_entry(
        "a",
        json!({ "role": "assistant", "content": [], "stopReason": "error",
                "errorMessage": "Connection error.: getaddrinfo ENOTFOUND openrouter.ai" }),
    );
    assert_eq!(
        lines(&[entry]),
        vec![line(
            LineWriter::Fault,
            "the model request failed: Connection error.: getaddrinfo ENOTFOUND openrouter.ai"
        )]
    );
}

#[test]
fn log_shows_nothing_for_a_failed_request_with_no_error_message() {
    let entry = message_entry(
        "a",
        json!({ "role": "assistant", "content": [], "stopReason": "error" }),
    );
    assert!(lines(&[entry]).is_empty());
}

// ---------------------------------------------------------------- faults

fn a_fault(text: &str) -> Fault {
    Fault {
        at: String::from("2026-11-22T10:00:00Z"),
        part: Part::Host,
        kind: FaultKind::Other,
        card: Some(3),
        text: Some(text.to_owned()),
    }
}

fn a_fault_no_text() -> Fault {
    Fault {
        at: String::from("2026-11-22T10:00:00Z"),
        part: Part::Host,
        kind: FaultKind::Other,
        card: Some(3),
        text: None,
    }
}

fn failed_request(id: &str, why: Option<&str>) -> Value {
    let mut message = json!({ "role": "assistant", "content": [], "stopReason": "error" });
    if let Some(why) = why {
        message["errorMessage"] = Value::from(why);
    }
    message_entry(id, message)
}

#[test]
fn the_fault_entrys_type_is_as_documented() {
    assert_eq!(FAULT_TYPE, "thread-flow-fault");
}

#[test]
fn no_reason_given_is_gone() {
    assert!(!sessions_text().contains("no reason given"));
}

fn sessions_text() -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sessions.rs"),
    )
    .expect("sessions.rs")
}

#[test]
fn fault_entry_is_pis_custom_entry_hung_on_the_last_entry() {
    let before = [
        json!({ "type": "session", "id": "the-session" }),
        user_entry("hello"),
        assistant_entry("hi"),
    ];
    assert_eq!(
        fault_entry(&before, &a_fault("boom")),
        json!({
            "type": "custom",
            "customType": "thread-flow-fault",
            "data": { "part": "host", "kind": "other", "text": "boom" },
            "id": "f0000003",
            "parentId": "a1",
            "timestamp": "2026-11-22T10:00:00Z",
        })
    );
}

#[test]
fn fault_entry_hangs_on_nothing_when_the_session_has_only_its_header_or_is_empty() {
    let header = [json!({ "type": "session", "id": "the-session" })];
    assert_eq!(
        fault_entry(&header, &a_fault("boom"))["parentId"],
        Value::Null
    );
    assert_eq!(fault_entry(&header, &a_fault("boom"))["id"], "f0000001");
    assert_eq!(fault_entry(&[], &a_fault("boom"))["parentId"], Value::Null);
    assert_eq!(fault_entry(&[], &a_fault("boom"))["id"], "f0000000");
}

#[test]
fn fault_entry_hangs_on_an_earlier_fault() {
    let first = fault_entry(&[user_entry("hello")], &a_fault("one"));
    let second = fault_entry(&[user_entry("hello"), first], &a_fault("two"));
    assert_eq!(second["parentId"], "f0000001");
    assert_eq!(second["id"], "f0000002");
}

#[test]
fn log_shows_a_fault_entry_as_the_faults_words() {
    let entry = fault_entry(&[], &a_fault("the model host is gone"));
    assert_eq!(
        lines(&[entry]),
        vec![line(LineWriter::Fault, "the model host is gone")]
    );
}

#[test]
fn log_shows_a_fault_entry_with_no_text_field_as_no_line_and_cuts_long_ones() {
    let bare = json!({ "type": "custom", "customType": "thread-flow-fault", "id": "f" });
    assert!(lines(&[bare]).is_empty());
    let long = fault_entry(&[], &a_fault(&"x".repeat(LIMITS.text_bytes + 1)));
    assert_eq!(lines(&[long])[0].text.len(), LIMITS.text_bytes);
}

#[test]
fn log_shows_a_fault_entry_with_no_text_as_no_line() {
    let bare = fault_entry(&[], &a_fault_no_text());
    assert!(lines(&[bare]).is_empty());
}

#[test]
fn log_shows_nothing_for_another_applications_custom_entry_or_a_message_typed_fault() {
    let other = json!({ "type": "custom", "customType": "someone-else", "data": { "text": "x" } });
    let message = json!({ "type": "message", "customType": "thread-flow-fault",
                          "data": { "text": "x" } });
    assert!(lines(&[other, message]).is_empty());
}

/// A session holding these questions and answers, in order, each as the core
/// writes it.
fn asked(asks: &[(Option<&str>, Option<&str>)]) -> Vec<Value> {
    let mut entries: Vec<Value> = Vec::new();
    for (question, answer) in asks {
        if let Some(question) = question {
            entries.push(question_entry(&entries, question, "2026-11-25T12:00:00Z"));
        }
        if let Some(answer) = answer {
            entries.push(answer_entry(&entries, answer, "2026-11-25T12:01:00Z"));
        }
    }
    entries
}

#[test]
fn exchanges_are_the_questions_the_person_answered_oldest_first() {
    let session = asked(&[
        (Some("which day?"), Some("friday")),
        (Some("which time?"), Some("noon")),
    ]);
    assert_eq!(
        exchanges(&session).0,
        vec![("which day?", "friday"), ("which time?", "noon")]
    );
}

#[test]
fn the_open_question_is_the_last_one_no_answer_follows() {
    assert_eq!(open_question(&[]), None);
    assert_eq!(
        open_question(&asked(&[(Some("which day?"), Some("friday"))])),
        None
    );
    assert_eq!(
        open_question(&asked(&[
            (Some("which day?"), Some("friday")),
            (Some("which time?"), None)
        ])),
        Some("which time?")
    );
}

#[test]
fn a_question_and_an_answer_are_entries_of_their_own_that_hang_on_the_last() {
    let session = asked(&[(Some("which day?"), Some("friday"))]);
    let knobs = |entry: &Value| {
        (
            entry
                .get("customType")
                .and_then(Value::as_str)
                .map(str::to_owned),
            entry.get("parentId").cloned(),
            entry.get("id").and_then(Value::as_str).map(str::to_owned),
        )
    };
    assert_eq!(
        (knobs(&session[0]).0, knobs(&session[0]).1.clone()),
        (
            Some(String::from("thread-flow-question")),
            Some(Value::Null)
        )
    );
    assert_eq!(
        (knobs(&session[1]).0, knobs(&session[1]).1),
        (
            Some(String::from("thread-flow-answer")),
            knobs(&session[0]).2.map(Value::from)
        )
    );
}

#[test]
fn last_failure_is_none_for_an_empty_session_or_one_whose_character_last_did_well() {
    assert_eq!(last_failure(&[]), None);
    assert_eq!(last_failure(&[user_entry("hello")]), None);
    assert_eq!(
        last_failure(&[failed_request("a0", Some("no")), assistant_entry("done")]),
        None
    );
    assert_eq!(
        last_failure(&[fault_entry(&[], &a_fault("boom")), assistant_entry("done")]),
        None
    );
}

#[test]
fn last_failure_is_the_last_requests_error() {
    assert_eq!(
        last_failure(&[
            assistant_entry("hi"),
            failed_request("a2", Some("no network"))
        ]),
        Some("no network")
    );
    assert_eq!(last_failure(&[failed_request("a2", None)]), None);
}

#[test]
fn last_failure_is_a_fault_at_the_end_even_after_a_good_answer() {
    let fault = fault_entry(&[], &a_fault("boom"));
    assert_eq!(
        last_failure(&[assistant_entry("done"), fault]),
        Some("boom")
    );
}

#[test]
fn last_failure_looks_past_what_the_character_did_not_say() {
    let entries = [
        failed_request("a2", Some("no network")),
        user_entry("try again"),
        tool_result_entry("a result"),
        json!({ "type": "custom", "customType": "someone-else" }),
    ];
    assert_eq!(last_failure(&entries), Some("no network"));
}

#[test]
fn last_failure_takes_only_an_assistants_error() {
    let user = message_entry(
        "u9",
        json!({ "role": "user", "content": "x", "stopReason": "error", "errorMessage": "no" }),
    );
    assert_eq!(last_failure(&[user]), None);
    let aborted = message_entry(
        "a9",
        json!({ "role": "assistant", "content": [], "stopReason": "aborted" }),
    );
    assert_eq!(last_failure(&[aborted]), None);
}

// ------------------------------------------------------- NOTIFY-content

#[test]
fn fault_round_trips_with_kind_and_no_text_through_json() {
    let fault = Fault {
        at: String::from("2026-11-22T10:00:00Z"),
        part: Part::Host,
        kind: FaultKind::Unreachable,
        card: Some(3),
        text: None,
    };
    let json = serde_json::to_value(&fault).expect("serialize");
    let back: Fault = serde_json::from_value(json).expect("deserialize");
    assert_eq!(back.kind, FaultKind::Unreachable);
    assert_eq!(back.text, None);
}

#[test]
fn each_fault_kind_round_trips_through_json() {
    let kinds = [
        FaultKind::Unreachable,
        FaultKind::Errored,
        FaultKind::Overran,
        FaultKind::Refused,
        FaultKind::Corrupt,
        FaultKind::Lost,
        FaultKind::Other,
    ];
    for kind in kinds {
        let fault = Fault {
            at: String::from("2026-11-22T10:00:00Z"),
            part: Part::Host,
            kind,
            card: None,
            text: Some(String::from("something")),
        };
        let json = serde_json::to_value(&fault).expect("serialize");
        let back: Fault = serde_json::from_value(json).expect("deserialize");
        assert_eq!(back.kind, kind);
    }
}

/// `NOTIFY-content`: a fault with no words, or one written before a fault
/// carried a kind at all, says nothing in the log rather than a blank line.
#[test]
fn fault_kind_type_a_fault_with_nothing_to_say_writes_no_line() {
    let old = json!({ "type": "custom", "customType": "thread-flow-fault",
                      "data": { "part": "host" } });
    assert!(lines(&[old]).is_empty());
}

#[test]
fn notify_content_last_failure_prefers_fault_entry_over_model_error() {
    let fault = fault_entry(&[], &a_fault("the host is gone"));
    let error = failed_request("a1", Some("network error"));
    // A fault entry is the authority, even when a model error appears after it.
    let entries = [error, fault];
    assert_eq!(last_failure(&entries), Some("the host is gone"));
}
