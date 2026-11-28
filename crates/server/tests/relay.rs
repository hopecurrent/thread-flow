// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The stand-in relay: each message is one line of JSON in the outbox file,
//! and nothing goes anywhere.

mod common;

use common::Scratch;
use serde_json::Value;
use std::fs;
use std::path::Path;
use thread_flow_ports::Banty;
use thread_flow_server::relay::{OUTBOX, OutboxRelay};

fn lines(file: &Path) -> Vec<Value> {
    let text = fs::read_to_string(file).expect("the outbox is there, in UTF-8");
    assert!(text.ends_with('\n'), "the last line is not ended");
    text.lines()
        .map(|line| serde_json::from_str(line).expect("each line is JSON"))
        .collect()
}

#[test]
fn the_outbox_file_is_named_banty_outbox() {
    assert_eq!(OUTBOX, "banty-outbox.jsonl");
}

#[test]
fn a_new_relay_writes_nothing_until_a_message_is_sent() {
    let scratch = Scratch::new("relay-new");
    let _relay = OutboxRelay::new(scratch.join(OUTBOX));
    assert!(Scratch::names(scratch.path()).is_empty());
}

#[test]
fn a_send_writes_one_line_holding_to_and_text() {
    let scratch = Scratch::new("relay-one");
    let mut relay = OutboxRelay::new(scratch.join(OUTBOX));
    relay.send("a colleague", "hello").expect("the send works");
    let lines = lines(&scratch.join(OUTBOX));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["to"], "a colleague");
    assert_eq!(lines[0]["text"], "hello");
}

#[test]
fn a_line_says_the_message_went_nowhere() {
    let scratch = Scratch::new("relay-nowhere");
    let mut relay = OutboxRelay::new(scratch.join(OUTBOX));
    relay.send("a colleague", "hello").expect("the send works");
    let lines = lines(&scratch.join(OUTBOX));
    let sent = lines[0]["sent"].as_str().expect("the line says where");
    assert!(sent.starts_with("nowhere"), "{sent}");
}

#[test]
fn two_sends_write_two_lines_in_order() {
    let scratch = Scratch::new("relay-two");
    let mut relay = OutboxRelay::new(scratch.join(OUTBOX));
    relay.send("ana", "first").expect("the send works");
    relay.send("ben", "second").expect("the send works");
    let lines = lines(&scratch.join(OUTBOX));
    assert_eq!(lines.len(), 2);
    assert_eq!(
        (&lines[0]["to"], &lines[0]["text"]),
        (&Value::from("ana"), &Value::from("first"))
    );
    assert_eq!(
        (&lines[1]["to"], &lines[1]["text"]),
        (&Value::from("ben"), &Value::from("second"))
    );
}

#[test]
fn a_text_with_line_breaks_stays_on_one_line() {
    let scratch = Scratch::new("relay-breaks");
    let mut relay = OutboxRelay::new(scratch.join(OUTBOX));
    let text = "one\ntwo\r\nthree \"quoted\" \u{2028} end";
    relay.send("ana\nben", text).expect("the send works");
    let lines = lines(&scratch.join(OUTBOX));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["to"], "ana\nben");
    assert_eq!(lines[0]["text"], text);
}

#[test]
fn a_send_keeps_what_the_outbox_already_held() {
    let scratch = Scratch::new("relay-keeps");
    fs::write(
        scratch.join(OUTBOX),
        b"{\"to\":\"x\",\"text\":\"earlier\"}\n",
    )
    .expect("written");
    let mut relay = OutboxRelay::new(scratch.join(OUTBOX));
    relay.send("ana", "later").expect("the send works");
    let lines = lines(&scratch.join(OUTBOX));
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["text"], "earlier");
    assert_eq!(lines[1]["text"], "later");
}

#[test]
fn a_send_makes_the_folders_the_outbox_needs() {
    let scratch = Scratch::new("relay-folders");
    let file = scratch.join("data/deep").join(OUTBOX);
    let mut relay = OutboxRelay::new(file.clone());
    relay.send("ana", "hello").expect("the send works");
    assert_eq!(lines(&file).len(), 1);
}

#[test]
fn a_clone_of_a_relay_writes_to_the_same_outbox() {
    let scratch = Scratch::new("relay-clone");
    let mut relay = OutboxRelay::new(scratch.join(OUTBOX));
    let mut other = relay.clone();
    relay.send("ana", "first").expect("the send works");
    other.send("ben", "second").expect("the send works");
    assert_eq!(lines(&scratch.join(OUTBOX)).len(), 2);
}

#[test]
fn a_send_to_an_outbox_under_a_file_fails() {
    let scratch = Scratch::new("relay-under-file");
    fs::write(scratch.join("file"), b"x").expect("the file can be written");
    let mut relay = OutboxRelay::new(scratch.join("file").join(OUTBOX));
    assert!(relay.send("ana", "hello").is_err());
}

#[test]
fn a_send_to_an_outbox_that_is_a_folder_fails() {
    let scratch = Scratch::new("relay-is-folder");
    let mut relay = OutboxRelay::new(scratch.path().to_path_buf());
    assert!(relay.send("ana", "hello").is_err());
}

#[cfg(unix)]
#[test]
fn a_send_to_a_read_only_outbox_fails_and_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("relay-read-only");
    let file = scratch.join(OUTBOX);
    fs::write(&file, b"").expect("the file can be written");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).expect("locked");
    let mut relay = OutboxRelay::new(file.clone());
    assert!(relay.send("ana", "hello").is_err());
    assert_eq!(fs::read(&file).expect("the file is there"), b"");
}
