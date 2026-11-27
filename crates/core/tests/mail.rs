// SPDX-License-Identifier: LicenseRef-Proprietary
//! The mail channel as the Inbox and thread screens read it: the mailboxes the
//! person connected, their threads newest first, and one thread's messages
//! oldest first (`specs/07-channels.md`, ADR 0002).

mod common;

use common::{kit_with, settings};
use std::time::SystemTime;
use thread_flow::resource::Kind;
use thread_flow::store::{MemoryStore, Store};
use thread_flow_core::core::Settings;
use thread_flow_core::host::ToHost;
use thread_flow_core::mail::{Mail, MailAccount, MailKind, Message, Thread};
use thread_flow_core::protocol::{
    ErrorKind, Intent, MailboxInput, MailboxKind, SettingsOp, StateName, View, ViewRef,
};
use thread_flow_core::resources::Registry;

fn mailbox(id: &str, label: &str, enabled: bool) -> MailAccount {
    MailAccount {
        id: id.to_owned(),
        label: label.to_owned(),
        address: format!("{id}@example.invalid"),
        kind: MailKind::Maildir,
        path: Some(String::from("/mail")),
        host: None,
        port: None,
        user: None,
        key_env: None,
        folder: None,
        enabled,
    }
}

fn with_mailboxes(accounts: &[MailAccount]) -> Settings {
    let settings = settings();
    let mut store = MemoryStore::new();
    let mut registry = settings
        .registry
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for account in accounts {
        registry
            .add_mailbox(&mut store, account.clone(), SystemTime::UNIX_EPOCH)
            .expect("the mailbox fits");
    }
    drop(registry);
    settings
}

fn message(id: &str, at: &str, body: &str) -> Message {
    Message {
        id: id.to_owned(),
        from: String::from("ada@example.invalid"),
        to: vec![String::from("grace@example.invalid")],
        subject: String::from("The bridge"),
        at: at.to_owned(),
        body: body.to_owned(),
        attachments: vec![String::from("plan.pdf")],
    }
}

fn thread(id: &str, messages: Vec<Message>) -> Thread {
    Thread {
        id: id.to_owned(),
        subject: String::from("The bridge"),
        participants: vec![
            String::from("ada@example.invalid"),
            String::from("grace@example.invalid"),
        ],
        messages,
    }
}

#[test]
fn the_inbox_lists_the_enabled_mailboxes_and_their_threads_newest_first() {
    let mut kit = kit_with(with_mailboxes(&[
        mailbox("work", "Work", true),
        mailbox("old", "Old", false),
    ]));
    kit.mail.add(
        "work",
        thread(
            "older",
            vec![message("one", "2026-11-01T10:00:00Z", "the older thread")],
        ),
    );
    kit.mail.add(
        "work",
        thread(
            "newer",
            vec![message("two", "2026-11-02T10:00:00Z", "the newer thread")],
        ),
    );
    kit.mail.add(
        "old",
        thread(
            "hidden",
            vec![message(
                "three",
                "2026-11-03T10:00:00Z",
                "a disabled mailbox",
            )],
        ),
    );

    let views = kit.show(ViewRef::Inbox);
    let Some(View::Inbox(view)) = views.first() else {
        panic!("the Inbox answers with its view, not {views:?}");
    };
    assert_eq!(view.mailboxes.len(), 2);
    assert_eq!(
        view.threads
            .iter()
            .map(|one| (one.account.as_str(), one.id.as_str()))
            .collect::<Vec<_>>(),
        [("work", "newer"), ("work", "older")]
    );
    assert_eq!(view.threads[0].messages, 1);
    assert_eq!(view.threads[0].participants[0], "ada@example.invalid");
}

#[test]
fn one_thread_keeps_its_messages_oldest_first_with_their_bodies_and_attachments() {
    let mut kit = kit_with(with_mailboxes(&[mailbox("work", "Work", true)]));
    kit.mail.add(
        "work",
        thread(
            "bridge",
            vec![
                message("second", "2026-11-02T10:00:00Z", "the answer"),
                message("first", "2026-11-01T10:00:00Z", "the question"),
            ],
        ),
    );

    let views = kit.intent(Intent::Show {
        view: ViewRef::Thread {
            account: String::from("work"),
            id: String::from("bridge"),
        },
    });
    let Some(View::Thread(view)) = views.first() else {
        panic!("a thread answers with its view, not {views:?}");
    };
    assert_eq!(view.account, "work");
    assert_eq!(view.id, "bridge");
    assert_eq!(
        view.messages
            .iter()
            .map(|one| (one.id.as_str(), one.body.as_str()))
            .collect::<Vec<_>>(),
        [("second", "the answer"), ("first", "the question")]
    );
    assert_eq!(view.messages[0].attachments, ["plan.pdf"]);
}

#[test]
fn a_disabled_mailbox_is_not_read() {
    let mut kit = kit_with(with_mailboxes(&[mailbox("old", "Old", false)]));
    kit.mail.add(
        "old",
        thread(
            "hidden",
            vec![message("one", "2026-11-01T10:00:00Z", "a disabled mailbox")],
        ),
    );

    let views = kit.intent(Intent::Show {
        view: ViewRef::Thread {
            account: String::from("old"),
            id: String::from("hidden"),
        },
    });
    let Some(View::Failed(failed)) = views.first() else {
        panic!("a disabled mailbox fails, not {views:?}");
    };
    assert_eq!(failed.error, ErrorKind::MailFailed);
}

#[test]
fn adding_a_mailbox_in_settings_makes_it_the_inboxs() {
    let mut kit = kit_with(settings());
    let views = kit.intent(Intent::Settings {
        op: SettingsOp::AddMailbox {
            mailbox: MailboxInput {
                id: String::from("work"),
                label: String::from("Work"),
                address: String::from("work@example.invalid"),
                kind: MailboxKind::Maildir,
                path: Some(String::from("/mail/work")),
                host: None,
                port: None,
                user: None,
                key_env: None,
                folder: None,
                enabled: true,
            },
        },
    });
    let Some(View::Settings(view)) = views.first() else {
        panic!("adding a mailbox answers with settings, not {views:?}");
    };
    assert_eq!(view.mailboxes[0].id, "work");

    kit.mail.add(
        "work",
        thread(
            "bridge",
            vec![message("one", "2026-11-01T10:00:00Z", "the question")],
        ),
    );
    let views = kit.show(ViewRef::Inbox);
    let Some(View::Inbox(view)) = views.first() else {
        panic!("the Inbox answers with its view, not {views:?}");
    };
    assert_eq!(view.mailboxes.len(), 1);
    assert_eq!(view.threads[0].id, "bridge");
}

#[test]
fn a_mailbox_account_is_checked_before_it_is_a_resource() {
    let good = mailbox("work", "Work", true);
    good.check().expect("a Maildir account fits");

    let mut imap = good.clone();
    imap.kind = MailKind::Imap;
    imap.path = None;
    imap.host = Some(String::from("mail.example.invalid"));
    imap.port = Some(993);
    imap.user = Some(String::from("work"));
    imap.key_env = Some(String::from("WORK_MAIL_KEY"));
    imap.check().expect("an IMAP account fits");

    let mut bad = good.clone();
    bad.id = String::from("Work");
    assert!(bad.check().is_err(), "an id is lowercase");

    bad = good.clone();
    bad.label = String::new();
    assert!(bad.check().is_err(), "a label is required");

    bad = good.clone();
    bad.address = String::new();
    assert!(bad.check().is_err(), "an address is required");

    bad = good.clone();
    bad.address = "a".repeat(321);
    assert!(bad.check().is_err(), "an address is bounded");

    bad = good.clone();
    bad.address = String::from("a\u{7}b@example.invalid");
    assert!(bad.check().is_err(), "an address has no control character");

    bad = good.clone();
    bad.path = None;
    assert!(bad.check().is_err(), "a Maildir needs a folder");

    bad = imap.clone();
    bad.host = None;
    assert!(bad.check().is_err(), "an IMAP account needs a host");

    bad = imap.clone();
    bad.port = Some(0);
    assert!(bad.check().is_err(), "an IMAP port is from 1");

    bad = imap.clone();
    bad.user = None;
    assert!(bad.check().is_err(), "an IMAP account needs a user");

    bad = imap;
    bad.key_env = Some(String::from("work-key"));
    assert!(bad.check().is_err(), "a key variable is uppercase");
}

#[test]
fn the_fake_mail_answers_a_test_and_keeps_the_account_it_tested() {
    let kit = kit_with(settings());
    let account = mailbox("work", "Work", true);
    assert_eq!(
        kit.mail.test(&account).expect("the fake answers"),
        "the fake mailbox answered"
    );
    assert_eq!(kit.mail.tested(), ["work"]);
}

#[test]
fn a_fake_thread_is_found_by_its_account_and_id() {
    let kit = kit_with(with_mailboxes(&[mailbox("work", "Work", true)]));
    kit.mail.add(
        "other",
        Thread {
            subject: String::from("Another bridge"),
            messages: vec![message("other", "2026-11-03T10:00:00Z", "another")],
            ..thread(
                "bridge",
                vec![message("other", "2026-11-03T10:00:00Z", "another")],
            )
        },
    );
    kit.mail.add(
        "work",
        thread(
            "bridge",
            vec![message("one", "2026-11-01T10:00:00Z", "the question")],
        ),
    );
    let opened = kit
        .mail
        .thread(&mailbox("work", "Work", true), "bridge")
        .expect("the work thread");
    assert_eq!(opened.messages[0].body, "the question");
}

#[test]
fn a_mailbox_is_updated_in_the_registry_and_the_store() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(Vec::new(), Vec::new());
    registry
        .add_mailbox(
            &mut store,
            mailbox("work", "Work", true),
            SystemTime::UNIX_EPOCH,
        )
        .expect("work");
    registry
        .add_mailbox(
            &mut store,
            mailbox("home", "Home", true),
            SystemTime::UNIX_EPOCH,
        )
        .expect("home");
    let renamed = mailbox("home", "House", true);
    registry
        .update_mailbox(&mut store, renamed.clone(), SystemTime::UNIX_EPOCH)
        .expect("rename");
    assert_eq!(registry.mailbox("home").expect("home").label, "House");
    assert_eq!(
        store
            .resource(Kind::Mailbox, "home")
            .expect("the store")
            .expect("the row")
            .name,
        "House"
    );
    registry
        .update_mailbox(&mut store, renamed, SystemTime::UNIX_EPOCH)
        .expect("the same label again");
    assert!(
        registry
            .update_mailbox(
                &mut store,
                mailbox("home", "Work", true),
                SystemTime::UNIX_EPOCH
            )
            .is_err(),
        "a label is unique"
    );
    assert!(
        registry
            .update_mailbox(
                &mut store,
                mailbox("missing", "Missing", true),
                SystemTime::UNIX_EPOCH
            )
            .is_err(),
        "a mailbox exists"
    );
}

#[test]
fn a_mailbox_is_removed_from_the_registry_and_the_store() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(Vec::new(), Vec::new());
    registry
        .add_mailbox(
            &mut store,
            mailbox("work", "Work", true),
            SystemTime::UNIX_EPOCH,
        )
        .expect("work");
    registry.remove_mailbox(&mut store, "work").expect("remove");
    assert!(registry.mailbox("work").is_none());
    assert!(
        store
            .resource(Kind::Mailbox, "work")
            .expect("the store")
            .is_none()
    );
    assert!(
        registry.remove_mailbox(&mut store, "work").is_err(),
        "a mailbox exists"
    );
}

#[test]
fn a_registry_loads_a_users_mailbox_back_from_the_store() {
    let mut store = MemoryStore::new();
    let mut registry = Registry::new(Vec::new(), Vec::new());
    registry
        .add_mailbox(
            &mut store,
            mailbox("work", "Work", true),
            SystemTime::UNIX_EPOCH,
        )
        .expect("work");
    let loaded = Registry::load(&store, Vec::new(), Vec::new()).expect("load");
    assert_eq!(loaded.mailbox("work").expect("work").label, "Work");
}

#[test]
fn a_thread_becomes_a_draft_card_the_person_edits_and_adds() {
    let mut kit = kit_with(with_mailboxes(&[mailbox("work", "Work", true)]));
    kit.mail.add(
        "work",
        thread(
            "bridge",
            vec![
                message("one", "2026-11-01T10:00:00Z", "the question"),
                message("two", "2026-11-02T10:00:00Z", "the answer"),
            ],
        ),
    );

    let views = kit.intent(Intent::FromThread {
        account: String::from("work"),
        id: String::from("bridge"),
        request: String::from("key"),
    });
    let Some(View::Go {
        view: ViewRef::Card { number },
    }) = views.first()
    else {
        panic!("a thread makes a card, and goes to it: {views:?}");
    };
    let views = kit.show(ViewRef::Card { number: *number });
    let Some(View::Card(card)) = views.first() else {
        panic!("the card answers with its view, not {views:?}");
    };
    assert_eq!(card.state, StateName::Draft);
    assert_eq!(card.what, "The bridge");
    let Some(ToHost::Run { prompt, .. }) = kit
        .host
        .records()
        .into_iter()
        .rev()
        .find(|record| matches!(record, ToHost::Run { .. }))
    else {
        panic!("the card maker was told to start");
    };
    assert!(prompt.contains("Subject: The bridge"), "{prompt}");
    assert!(prompt.contains("the question"), "{prompt}");
    assert!(prompt.contains("the answer"), "{prompt}");
}

#[test]
fn a_thread_asked_for_twice_makes_one_card() {
    let mut kit = kit_with(with_mailboxes(&[mailbox("work", "Work", true)]));
    kit.mail.add(
        "work",
        thread(
            "bridge",
            vec![message("one", "2026-11-01T10:00:00Z", "the question")],
        ),
    );
    let ask = |kit: &mut common::Kit| {
        kit.intent(Intent::FromThread {
            account: String::from("work"),
            id: String::from("bridge"),
            request: String::from("key"),
        })
    };
    let first = ask(&mut kit);
    let second = ask(&mut kit);
    assert_eq!(first, second);
    assert_eq!(kit.list().cards.len(), 1);
}

#[test]
fn a_thread_that_is_not_there_makes_no_card() {
    let mut kit = kit_with(with_mailboxes(&[mailbox("work", "Work", true)]));
    let views = kit.intent(Intent::FromThread {
        account: String::from("work"),
        id: String::from("missing"),
        request: String::from("key"),
    });
    let Some(View::Failed(failed)) = views.first() else {
        panic!("a missing thread fails, not {views:?}");
    };
    assert_eq!(failed.error, ErrorKind::MailFailed);
    assert!(kit.list().cards.is_empty());
}
