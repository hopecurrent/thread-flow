// SPDX-License-Identifier: LicenseRef-Proprietary
//! The mail adapter over a Maildir folder: every message is parsed into the
//! core's normalized thread and message records, with its subject, body,
//! attachments, and unread state (`specs/07-channels.md`, ADR 0002).

mod common;

use common::{Scratch, put};
use thread_flow_core::mail::{Mail, MailAccount, MailKind};
use thread_flow_program::mail::Mailboxes;

fn account(path: &std::path::Path) -> MailAccount {
    MailAccount {
        id: String::from("work"),
        label: String::from("Work"),
        address: String::from("work@example.invalid"),
        kind: MailKind::Maildir,
        path: Some(path.display().to_string()),
        host: None,
        port: None,
        user: None,
        key_env: None,
        folder: None,
        enabled: true,
    }
}

fn first() -> String {
    String::from(
        "From: Ada <ada@example.invalid>\n\
         To: Grace <grace@example.invalid>\n\
         Subject: Re: The bridge\n\
         Date: Mon, 02 Nov 2026 10:00:00 +0000\n\
         Message-ID: <one@example.invalid>\n\
         MIME-Version: 1.0\n\
         Content-Type: text/plain\n\
         \n\
         the question\n",
    )
}

fn second() -> String {
    String::from(
        "From: Grace <grace@example.invalid>\n\
         To: Ada <ada@example.invalid>\n\
         Subject: Re: The bridge\n\
         Date: Mon, 02 Nov 2026 11:00:00 +0000\n\
         Message-ID: <two@example.invalid>\n\
         References: <one@example.invalid>\n\
         MIME-Version: 1.0\n\
         Content-Type: multipart/mixed; boundary=\"edge\"\n\
         \n\
         --edge\n\
         Content-Type: text/plain\n\
         \n\
         the answer\n\
         --edge\n\
         Content-Type: application/pdf; name=\"plan.pdf\"\n\
         Content-Disposition: attachment; filename=\"plan.pdf\"\n\
         \n\
         the plan\n\
         --edge--\n",
    )
}

#[test]
fn a_maildir_reads_as_one_thread_with_its_messages_oldest_first() {
    let scratch = Scratch::new("maildir-thread");
    let maildir = scratch.join("mail");
    put(&maildir.join("cur/one:2,S"), &first());
    put(&maildir.join("new/two"), &second());
    let account = account(&maildir);

    let threads = Mailboxes::new()
        .threads(&account)
        .expect("the maildir reads");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].subject, "The bridge");
    assert_eq!(threads[0].messages, 2);
    assert!(threads[0].unread);
    assert_eq!(
        threads[0].participants,
        ["ada@example.invalid", "grace@example.invalid"]
    );

    let thread = Mailboxes::new()
        .thread(&account, &threads[0].id)
        .expect("the thread reads");
    assert_eq!(
        thread
            .messages
            .iter()
            .map(|one| (one.from.as_str(), one.body.as_str()))
            .collect::<Vec<_>>(),
        [
            ("ada@example.invalid", "the question\n"),
            ("grace@example.invalid", "the answer"),
        ]
    );
    assert_eq!(thread.messages[1].attachments, ["plan.pdf"]);
}

#[test]
fn a_maildir_answers_its_test_with_how_many_messages_it_holds() {
    let scratch = Scratch::new("maildir-test");
    let maildir = scratch.join("mail");
    put(&maildir.join("cur/one:2,S"), &first());
    assert_eq!(
        Mailboxes::new()
            .test(&account(&maildir))
            .expect("the maildir answers"),
        "answered with 1 messages"
    );
}

#[test]
fn a_maildir_folder_that_is_not_there_says_so() {
    let scratch = Scratch::new("maildir-gone");
    let err = Mailboxes::new()
        .test(&account(&scratch.join("nowhere")))
        .expect_err("the folder is not there");
    assert!(err.contains("is not there"), "{err}");
}

#[test]
fn a_thread_that_is_not_in_the_maildir_says_so() {
    let scratch = Scratch::new("maildir-no-thread");
    let maildir = scratch.join("mail");
    put(&maildir.join("cur/one:2,S"), &first());
    let err = Mailboxes::new()
        .thread(&account(&maildir), "missing")
        .expect_err("the thread is not there");
    assert_eq!(err, "there is no thread missing");
}

#[test]
fn an_imap_account_with_no_key_in_the_environment_says_so_before_connecting() {
    let mut imap = account(&std::path::PathBuf::from("/mail"));
    imap.kind = MailKind::Imap;
    imap.path = None;
    imap.host = Some(String::from("mail.example.invalid"));
    imap.port = Some(993);
    imap.user = Some(String::from("work"));
    imap.key_env = Some(String::from("THREAD_FLOW_TEST_MISSING_MAIL_KEY"));
    let err = Mailboxes::new().test(&imap).expect_err("there is no key");
    assert!(err.contains("no password"), "{err}");
}
