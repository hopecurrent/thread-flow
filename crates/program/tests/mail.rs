// SPDX-License-Identifier: LicenseRef-Proprietary
//! The mail adapter over a Maildir folder: every message is parsed into the
//! core's normalized thread and message records, with its subject, body,
//! attachments, and unread state (`specs/07-channels.md`, ADR 0002).

mod common;

use common::{Scratch, put};
use thread_flow_core::mail::{Draft, Mail, MailAccount, MailKind};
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

/// An IMAP account whose key is in this environment variable, pointing at a
/// host that is not there.
fn imap_account(key_env: &str) -> MailAccount {
    let mut imap = account(&std::path::PathBuf::from("/mail"));
    imap.kind = MailKind::Imap;
    imap.path = None;
    imap.host = Some(String::from("mail.example.invalid"));
    imap.port = Some(993);
    imap.user = Some(String::from("work"));
    imap.key_env = Some(String::from(key_env));
    imap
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
    let imap = imap_account("THREAD_FLOW_TEST_MISSING_MAIL_KEY");
    let err = Mailboxes::new().test(&imap).expect_err("there is no key");
    assert!(err.contains("no password"), "{err}");
}

// ------------------------------------------------------------- write path

fn draft() -> Draft {
    Draft {
        to: vec![String::from("ada@example.invalid")],
        subject: String::from("Re: The bridge"),
        body: String::from("the reply"),
        message_id: String::from("<reply@thread-flow.invalid>"),
        in_reply_to: Some(String::from("<one@example.invalid>")),
        references: vec![String::from("<one@example.invalid>")],
    }
}

#[test]
fn a_maildir_sends_a_draft_into_its_sent_folder() {
    let scratch = Scratch::new("maildir-send");
    let maildir = scratch.join("mail");
    put(&maildir.join("cur/one:2,S"), &first());
    put(&maildir.join("new/two"), &second());
    let account = account(&maildir);

    let sent = Mailboxes::new()
        .send(&account, &draft())
        .expect("the maildir sends");
    assert_eq!(sent, "<reply@thread-flow.invalid>");

    let at = maildir.join("sent/new");
    let mut written: Vec<_> = std::fs::read_dir(&at)
        .expect("the sent folder")
        .map(|one| one.expect("an entry").path())
        .collect();
    assert_eq!(written.len(), 1, "one message in the sent folder");
    let text =
        std::fs::read_to_string(written.pop().expect("the message")).expect("the message reads");
    assert!(text.contains("From: work@example.invalid"), "{text}");
    assert!(text.contains("To: ada@example.invalid"), "{text}");
    assert!(text.contains("Subject: Re: The bridge"), "{text}");
    assert!(
        text.contains("Message-ID: <reply@thread-flow.invalid>"),
        "{text}"
    );
    assert!(
        text.contains("In-Reply-To: <one@example.invalid>"),
        "{text}"
    );
    assert!(text.contains("References: <one@example.invalid>"), "{text}");
    assert!(text.ends_with("the reply"), "{text}");

    // The thread the draft answers is untouched.
    let threads = Mailboxes::new()
        .threads(&account)
        .expect("the maildir reads");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].messages, 2);
}

#[test]
fn a_draft_that_does_not_fit_is_refused_before_anything_is_written() {
    let scratch = Scratch::new("maildir-send-refused");
    let maildir = scratch.join("mail");
    put(&maildir.join("cur/one:2,S"), &first());
    let mut draft = draft();
    draft.to.clear();
    let err = Mailboxes::new()
        .send(&account(&maildir), &draft)
        .expect_err("a draft with no recipient");
    assert!(err.contains("at least one recipient"), "{err}");
    assert!(
        !maildir.join("sent").exists(),
        "nothing was written to the sent folder"
    );
}

#[test]
fn an_imap_account_cannot_send_yet() {
    let imap = imap_account("THREAD_FLOW_TEST_MAIL_KEY");
    let err = Mailboxes::new()
        .send(&imap, &draft())
        .expect_err("sending over IMAP is not built");
    assert!(err.contains("not built yet"), "{err}");
}
