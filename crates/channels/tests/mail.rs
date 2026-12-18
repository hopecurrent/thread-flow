// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The mail adapter over a Maildir folder: every message is parsed into the
//! normalized thread and message records, with its subject, body,
//! attachments, and unread state (`specs/07-channels.md`, ADR 0002).
//!
//! A Maildir keeps each message's flags after `:` in its file's name. Its
//! cases run where this device's names hold `:` (`MAIL-maildir`), as the
//! system part says (`thread_flow_system::name_holds`); where they cannot,
//! as on Windows, the adapter refuses every Maildir operation in words
//! (`MAIL-maildir-names`), and the refusal's cases run instead. Each case
//! says on its standard error when this device is not the one it is for.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thread_flow_channels::Mailboxes;
use thread_flow_ports::{Draft, Mail, MailAccount, MailKind};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder for one mailbox test, removed when the value is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!(
            "thread-flow-mail-{test}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&root).expect("the mailbox folder can be made");
        Scratch(fs::canonicalize(&root).expect("the folder has a real place"))
    }

    fn join(&self, rest: &str) -> PathBuf {
        self.0.join(rest)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

/// Writes `text` at `path`, making its folders.
fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    fs::write(path, text).expect("the file");
}

/// Runs `case` on a device whose file names hold `:`, as a Maildir needs
/// (`MAIL-maildir`); on another device it says so and runs nothing, and the
/// refusal's cases hold there instead.
fn where_names_hold_colon(case: impl FnOnce()) {
    holds_colon_then(true, case);
}

/// Runs `case` on a device whose file names cannot hold `:`
/// (`MAIL-maildir-names`); on another device it says so and runs nothing.
fn where_names_cannot_hold_colon(case: impl FnOnce()) {
    holds_colon_then(false, case);
}

fn holds_colon_then(holds: bool, case: impl FnOnce()) {
    if thread_flow_system::name_holds(':') == holds {
        case();
    } else {
        eprintln!(
            "not run: this case is for a device whose file names {} hold ':'",
            if holds { "do" } else { "cannot" }
        );
    }
}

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

/// The adapter groups a message by its references, in-reply-to, its own message id, or
/// its file name, and a thread's messages come oldest first (`MAIL-group`).
#[test]
fn a_maildir_reads_as_one_thread_with_its_messages_oldest_first() {
    where_names_hold_colon(|| {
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
    });
}

/// A test answers in one line and reads no message body, and a Maildir test names its
/// message count (`MAIL-test`).
#[test]
fn a_maildir_answers_its_test_with_how_many_messages_it_holds() {
    where_names_hold_colon(|| {
        let scratch = Scratch::new("maildir-test");
        let maildir = scratch.join("mail");
        put(&maildir.join("cur/one:2,S"), &first());
        assert_eq!(
            Mailboxes::new()
                .test(&account(&maildir))
                .expect("the maildir answers"),
            "answered with 1 messages"
        );
    });
}

/// A Maildir test says the folder is not there when it is not (`MAIL-test`).
#[test]
fn a_maildir_folder_that_is_not_there_says_so() {
    where_names_hold_colon(|| {
        let scratch = Scratch::new("maildir-gone");
        let err = Mailboxes::new()
            .test(&account(&scratch.join("nowhere")))
            .expect_err("the folder is not there");
        assert!(err.contains("is not there"), "{err}");
    });
}

#[test]
fn a_maildir_folder_that_is_not_there_reads_as_no_threads() {
    where_names_hold_colon(|| {
        let scratch = Scratch::new("maildir-no-folder");
        let threads = Mailboxes::new()
            .threads(&account(&scratch.join("nowhere")))
            .expect("a missing Maildir is empty, not broken");
        assert!(threads.is_empty());
    });
}

#[test]
fn a_maildir_path_that_is_a_file_says_so() {
    where_names_hold_colon(|| {
        let scratch = Scratch::new("maildir-file");
        let maildir = scratch.join("mail");
        put(&maildir, "not a folder");
        let err = Mailboxes::new()
            .threads(&account(&maildir))
            .expect_err("a file is not a Maildir");
        assert!(err.contains("is not a folder"), "{err}");
    });
}

/// A path that goes through a file is not a folder either, for a list of
/// threads and for a test, on every system (`MAIL-maildir`).
#[test]
fn a_maildir_path_through_a_file_is_not_a_folder_for_its_threads() {
    where_names_hold_colon(|| {
        let scratch = Scratch::new("maildir-through-file-threads");
        put(&scratch.join("file"), "not a folder");
        let err = Mailboxes::new()
            .threads(&account(&scratch.join("file").join("inner")))
            .expect_err("a path through a file is not a Maildir");
        assert!(err.contains("is not a folder"), "{err}");
    });
}

#[test]
fn a_maildir_path_through_a_file_is_not_a_folder_for_its_test() {
    where_names_hold_colon(|| {
        let scratch = Scratch::new("maildir-through-file-test");
        put(&scratch.join("file"), "not a folder");
        let err = Mailboxes::new()
            .test(&account(&scratch.join("file").join("inner")))
            .expect_err("a path through a file is not a Maildir");
        assert!(err.contains("is not a folder"), "{err}");
    });
}

fn unread(folder: &str, file: &str, test: &str) -> bool {
    let scratch = Scratch::new(test);
    let maildir = scratch.join("mail");
    put(&maildir.join(format!("{folder}/{file}")), &first());
    let threads = Mailboxes::new()
        .threads(&account(&maildir))
        .expect("the maildir reads");
    assert_eq!(threads.len(), 1);
    threads[0].unread
}

/// The Maildir adapter reads regular files in `new` and `cur`, and a file in `new` or
/// one in `cur` without the `S` flag is unread (`MAIL-maildir`).
#[test]
fn a_maildir_reads_unread_from_the_folder_and_the_file_name() {
    where_names_hold_colon(|| {
        assert!(unread("new", "one:2,S", "new-with-read-flag"));
        assert!(!unread("cur", "one:2,S", "cur-with-read-flag"));
        assert!(unread("cur", "one", "cur-without-flags"));
        assert!(unread("cur", "one:2,", "cur-without-the-s-flag"));
    });
}

/// A file's flags are read after `:2,` and nowhere else: an `S` before it
/// is part of the name, not a flag (`MAIL-maildir`).
#[test]
fn a_maildir_reads_no_flag_before_the_colon() {
    where_names_hold_colon(|| {
        assert!(unread("cur", "Sone:2,", "cur-with-s-in-the-name"));
    });
}

#[test]
fn a_thread_that_is_not_in_the_maildir_says_so() {
    where_names_hold_colon(|| {
        let scratch = Scratch::new("maildir-no-thread");
        let maildir = scratch.join("mail");
        put(&maildir.join("cur/one:2,S"), &first());
        let err = Mailboxes::new()
            .thread(&account(&maildir), "missing")
            .expect_err("the thread is not there");
        assert_eq!(err, "there is no thread missing");
    });
}

/// An IMAP account's password comes from the environment variable it names, and a
/// missing key fails before any connection (`MAIL-key`, `MAIL-imap`).
#[test]
fn an_imap_account_with_no_key_in_the_environment_says_so_before_connecting() {
    let imap = imap_account("THREAD_FLOW_TEST_MISSING_MAIL_KEY");
    let err = Mailboxes::new().test(&imap).expect_err("there is no key");
    assert!(err.contains("no password"), "{err}");
}

#[test]
fn an_imap_account_with_no_key_cannot_list_threads() {
    let imap = imap_account("THREAD_FLOW_TEST_MISSING_MAIL_KEY");
    let err = Mailboxes::new()
        .threads(&imap)
        .expect_err("there is no key");
    assert!(err.contains("no password"), "{err}");
}

/// A message holds its id, sender, recipients, subject, time, body, and attachment
/// names, and its time is RFC 3339 in UTC (`MAIL-message`).
#[test]
fn a_message_keeps_its_references_and_each_recipient_once() {
    where_names_hold_colon(|| {
        let scratch = Scratch::new("maildir-headers");
        let maildir = scratch.join("mail");
        let text = "From: Ada <ada@example.invalid>\n\
                    To: Grace <grace@example.invalid>, Ada <ada@example.invalid>\n\
                    Cc: Grace <grace@example.invalid>\n\
                    Subject: Re: The bridge\n\
                    Date: Mon, 02 Nov 2026 12:00:00 +0000\n\
                    Message-ID: <three@example.invalid>\n\
                    References: <one@example.invalid> <two@example.invalid>\n\
                    In-Reply-To: <two@example.invalid>\n\
                    MIME-Version: 1.0\n\
                    Content-Type: text/plain\n\
                    \n\
                    the second answer\n";
        put(&maildir.join("cur/three:2,S"), text);
        let account = account(&maildir);
        let threads = Mailboxes::new()
            .threads(&account)
            .expect("the maildir reads");
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].id, "one@example.invalid");
        let thread = Mailboxes::new()
            .thread(&account, &threads[0].id)
            .expect("the thread reads");
        assert_eq!(
            thread.messages[0].references,
            ["one@example.invalid", "two@example.invalid"]
        );
        assert_eq!(
            thread.messages[0].to,
            ["grace@example.invalid", "ada@example.invalid"]
        );
    });
}

// ------------------------------------------------- names that cannot hold ':'

/// What `operation` answers on a device whose file names cannot hold `:`
/// (`MAIL-maildir-names`): its refusal, and whether a sent folder was
/// written. The Maildir is there, with a message whose name needs no `:`,
/// so a refusal is not for want of one.
fn refused(
    test: &str,
    operation: impl FnOnce(&Mailboxes, &MailAccount) -> Result<(), String>,
) -> (String, bool) {
    let scratch = Scratch::new(test);
    let maildir = scratch.join("mail");
    put(&maildir.join("new").join("one"), &first());
    let err = operation(&Mailboxes::new(), &account(&maildir)).expect_err("a Maildir is refused");
    (err, maildir.join("sent").exists())
}

/// Whether `err` says the names cannot hold `:` and that IMAP reads the
/// mailbox, and whether a sent folder was written.
fn said((err, wrote): &(String, bool)) -> (bool, bool, bool) {
    (
        err.contains("cannot hold ':'"),
        err.contains("IMAP"),
        *wrote,
    )
}

/// `MAIL-maildir-names`: each operation is refused at its start, with words
/// that say the names cannot hold `:` and that IMAP reads the mailbox, and
/// nothing is written.
#[test]
fn a_maildirs_threads_are_refused_where_names_cannot_hold_its_colon() {
    where_names_cannot_hold_colon(|| {
        let answer = refused("refused-threads", |mail, account| {
            mail.threads(account).map(drop)
        });
        assert_eq!(said(&answer), (true, true, false), "{}", answer.0);
    });
}

#[test]
fn a_maildirs_thread_is_refused_where_names_cannot_hold_its_colon() {
    where_names_cannot_hold_colon(|| {
        let answer = refused("refused-thread", |mail, account| {
            mail.thread(account, "one@example.invalid").map(drop)
        });
        assert_eq!(said(&answer), (true, true, false), "{}", answer.0);
    });
}

#[test]
fn a_maildirs_test_is_refused_where_names_cannot_hold_its_colon() {
    where_names_cannot_hold_colon(|| {
        let answer = refused("refused-test", |mail, account| mail.test(account).map(drop));
        assert_eq!(said(&answer), (true, true, false), "{}", answer.0);
    });
}

#[test]
fn a_maildirs_send_is_refused_where_names_cannot_hold_its_colon_and_writes_nothing() {
    where_names_cannot_hold_colon(|| {
        let answer = refused("refused-send", |mail, account| {
            mail.send(account, &draft()).map(drop)
        });
        assert_eq!(said(&answer), (true, true, false), "{}", answer.0);
    });
}

/// The refusal reads as one sentence: its lines are joined with one space,
/// never a run of them (as `Why::Older`'s words were fixed to read).
#[test]
fn a_maildir_refused_for_its_colon_reads_as_one_sentence() {
    where_names_cannot_hold_colon(|| {
        let (err, _) = refused("refused-words", |mail, account| {
            mail.threads(account).map(drop)
        });
        assert!(!err.contains("  "), "{err:?}");
    });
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

/// A Maildir adapter writes the draft as one message in the account's sent folder,
/// creating the folder when it is not there (`MAIL-send`).
#[test]
fn a_maildir_sends_a_draft_into_its_sent_folder() {
    where_names_hold_colon(|| {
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
        let text = std::fs::read_to_string(written.pop().expect("the message"))
            .expect("the message reads");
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
    });
}

/// A draft names at least one recipient, and each recipient is an address of at most
/// 320 bytes with no control character (`MAIL-draft`).
#[test]
fn a_draft_that_does_not_fit_is_refused_before_anything_is_written() {
    where_names_hold_colon(|| {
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
    });
}

/// An IMAP adapter answers with words that say it cannot send yet, and writes nothing
/// (`MAIL-send`).
#[test]
fn an_imap_account_cannot_send_yet() {
    let imap = imap_account("THREAD_FLOW_TEST_MAIL_KEY");
    let err = Mailboxes::new()
        .send(&imap, &draft())
        .expect_err("sending over IMAP is not built");
    assert!(err.contains("not built yet"), "{err}");
}
