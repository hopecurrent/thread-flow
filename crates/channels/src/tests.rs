// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this module is test code, not shipped source (ADR 0016)"
)]
//! The IMAP adapter against a mail server on loopback. TLS is the transport's
//! own, so the server speaks plain IMAP and the session under test is the same
//! code (`MAIL-imap`, `MAIL-imap-wait`).

use super::{Flag, count_folder, imap_client, is_unread, nonempty, read_folder, summaries};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[test]
fn a_seen_message_is_read_and_an_unflagged_one_is_unread() {
    assert!(!is_unread(&[Flag::Seen]));
    assert!(is_unread(&[]));
}

#[test]
fn an_empty_key_is_no_key() {
    assert_eq!(
        nonempty(String::from("secret")),
        Some(String::from("secret"))
    );
    assert_eq!(nonempty(String::new()), None);
}

/// One message the server holds.
struct Held {
    uid: u32,
    seen: bool,
    raw: String,
}

/// What the server holds when its one session ends.
struct Left {
    commands: Vec<String>,
    seen: Vec<bool>,
}

fn held(uid: u32, seen: bool) -> Held {
    Held {
        uid,
        seen,
        raw: format!(
            "From: Ada <ada@example.invalid>\r\n\
             Subject: message {uid}\r\n\
             Date: Mon, 02 Nov 2026 10:00:{uid} +0000\r\n\
             Message-ID: <{uid}@example.invalid>\r\n\
             \r\n\
             body {uid}\r\n"
        ),
    }
}

/// A mail server for one session. It follows RFC 3501, section 6.4.5: a fetch of
/// `RFC822` or `BODY[]` in a folder opened to write marks the message seen and
/// says so, `BODY.PEEK[]` does not, and flags come only when asked or changed.
fn server(mut mail: Vec<Held>) -> (imap::Session<TcpStream>, JoinHandle<Left>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let at = listener.local_addr().expect("the port");
    let served = thread::spawn(move || {
        let (mut out, _) = listener.accept().expect("the adapter connects");
        let lines = BufReader::new(out.try_clone().expect("the same socket")).lines();
        out.write_all(b"* OK ready\r\n").expect("the greeting");
        let mut commands = Vec::new();
        let mut writable = false;
        for line in lines {
            let line = line.expect("a command");
            let (tag, command) = line.split_once(' ').expect("a tag and a command");
            commands.push(command.to_owned());
            let verb = command.split(' ').next().unwrap_or_default();
            let said = match verb {
                "SELECT" | "EXAMINE" => {
                    writable = verb == "SELECT";
                    format!("* {} EXISTS\r\n", mail.len())
                }
                "FETCH" => fetched(&mut mail, command, writable),
                _ => String::new(),
            };
            write!(out, "{said}{tag} OK done\r\n").expect("the answer");
            if verb == "LOGOUT" {
                break;
            }
        }
        Left {
            commands,
            seen: mail.iter().map(|one| one.seen).collect(),
        }
    });
    let mut client = imap::Client::new(TcpStream::connect(at).expect("the server is there"));
    client.read_greeting().expect("the greeting");
    let session = client
        .login("work", "secret")
        .map_err(|(err, _)| err)
        .expect("the server signs anyone in");
    (session, served)
}

fn fetched(mail: &mut [Held], command: &str, writable: bool) -> String {
    let peek = command.contains("BODY.PEEK[]");
    let item = if command.contains("RFC822") {
        "RFC822"
    } else {
        "BODY[]"
    };
    let mut said = String::new();
    for (at, one) in mail.iter_mut().enumerate() {
        let marks = writable && !peek && !one.seen;
        one.seen |= marks;
        let flags = match (marks || command.contains("FLAGS"), one.seen) {
            (false, _) => "",
            (true, true) => "FLAGS (\\Seen) ",
            (true, false) => "FLAGS () ",
        };
        said.push_str(&format!(
            "* {} FETCH (UID {} {flags}{item} {{{}}}\r\n{})\r\n",
            at + 1,
            one.uid,
            one.raw.len(),
            one.raw
        ));
    }
    said
}

/// Reading a folder leaves every message as the person left it: an unread one
/// stays unread (`MAIL-imap`).
#[test]
fn reading_an_imap_folder_marks_no_message_seen() {
    let (session, served) = server(vec![held(11, true), held(12, false)]);

    let read = read_folder(session, "INBOX").expect("the folder reads");

    let left = served.join().expect("the server ends");
    assert_eq!(read.len(), 2);
    assert_eq!(left.seen, [true, false], "{:?}", left.commands);
}

/// The flags and the body are the server's own (`MAIL-message`, `MAIL-thread`).
#[test]
fn an_imap_thread_is_unread_as_the_server_says() {
    let (session, served) = server(vec![held(11, true), held(12, false)]);

    let read = read_folder(session, "INBOX").expect("the folder reads");

    served.join().expect("the server ends");
    assert_eq!(
        summaries(&read)
            .iter()
            .map(|one| (one.subject.as_str(), one.unread))
            .collect::<Vec<_>>(),
        [("message 12", true), ("message 11", false)]
    );
    assert_eq!(read[0].message.body, "body 11\r\n");
}

/// A test opens the folder to read only, and reads no message (`MAIL-test`).
#[test]
fn an_imap_test_counts_the_folder_without_opening_it_to_write() {
    let (session, served) = server(vec![held(11, true), held(12, false)]);

    let count = count_folder(session, "INBOX").expect("the folder opens");

    let left = served.join().expect("the server ends");
    assert_eq!(count, 2);
    assert_eq!(left.commands[1..], ["EXAMINE \"INBOX\"", "LOGOUT"]);
}

/// A server that takes the connection and says nothing ends the call with words,
/// not with a frozen app (`MAIL-imap-wait`).
#[test]
fn a_mail_server_that_says_nothing_is_given_up_on() {
    let silent = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let port = silent.local_addr().expect("the port").port();
    let (answer, answered) = mpsc::channel();

    thread::spawn(move || {
        let refused = imap_client("127.0.0.1", port, Duration::from_millis(100)).err();
        answer.send(refused)
    });

    let refused = answered
        .recv_timeout(Duration::from_secs(5))
        .expect("the call ends")
        .expect("there is no session");
    assert!(refused.contains("did not answer in time"), "{refused}");
}
