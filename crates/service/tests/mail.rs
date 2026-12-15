// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The mail channel as the Inbox and thread screens read it: the mailboxes the
//! person connected, their threads newest first, and one thread's messages
//! oldest first (`specs/07-channels.md`, ADR 0002).

mod common;

use common::{email, kit_with, kit_with_doers, settings};
use rstest::rstest;
use std::time::SystemTime;
use thread_flow_domain::resource::Kind;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Store;
use thread_flow_ports::host::{Ending, FromHost, HostError, Outcome, Question, ToHost, Tool};
use thread_flow_ports::{DoerId, DoerInfo};
use thread_flow_ports::{Draft, Mail, MailAccount, MailKind, Message, Thread};
use thread_flow_protocol::{
    ActionKind, Decision, DoerChoice, ErrorKind, Intent, LIMITS, MailboxInput, MailboxKind,
    Permission, SettingsOp, StateName, View, ViewRef,
};
use thread_flow_service::core::{NAME_BYTES, Settings};
use thread_flow_service::fakes::FakeDoers;
use thread_flow_service::mail::{PROMPT_BYTES, prompt_for};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::Registry;
use thread_flow_service::runs;
use thread_flow_service::runs::run_id;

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
        references: Vec::new(),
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

/// Adds the "bridge" thread, one message long, to a kit's "work" mailbox.
fn add_the_bridge(kit: &mut common::Kit) {
    kit.mail.add(
        "work",
        thread(
            "bridge",
            vec![message("one", "2026-11-01T10:00:00Z", "the question")],
        ),
    );
}

/// The `Inbox` view holds every account and the threads of every enabled one, newest
/// first across accounts (`MAIL-inbox`).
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

/// The `Thread` view holds one thread's messages oldest first, with their bodies and
/// attachment names (`MAIL-thread`, `MAIL-open`).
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

/// A disabled account is never read (`MAIL-inbox`).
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
fn a_thread_longer_than_the_prompt_is_cut_on_a_character_boundary() {
    let mut empty = thread("bridge", vec![message("one", "2026-11-01T10:00:00Z", "")]);
    let body_at = prompt_for(&empty).len();
    assert!(body_at < PROMPT_BYTES);
    let shift = if (PROMPT_BYTES - body_at).is_multiple_of(2) {
        1
    } else {
        0
    };
    let body = format!("{}{}", "a".repeat(shift), "\u{00e9}".repeat(PROMPT_BYTES));
    empty.messages[0].body = body;
    let text = prompt_for(&empty);
    assert!(
        text.ends_with("more bytes of the thread are not here.)"),
        "the prompt counts what it left out: {text}"
    );
    assert!(text.len() > PROMPT_BYTES);
}

/// A settings operation adds one mailbox account, and the `Inbox` and `Settings`
/// views hold it (`MAIL-settings`).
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

    add_the_bridge(&mut kit);
    let views = kit.show(ViewRef::Inbox);
    let Some(View::Inbox(view)) = views.first() else {
        panic!("the Inbox answers with its view, not {views:?}");
    };
    assert_eq!(view.mailboxes.len(), 1);
    assert_eq!(view.threads[0].id, "bridge");
}

/// A mailbox account holds its id, label, address, kind, enabled state, and the fields
/// its kind needs, and the service refuses one that does not fit
/// (`MAIL-account`, `MAIL-validate`, `MAIL-resource`).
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

/// Every mailbox is read and tested through the one mail port (`MAIL-port`), and a
/// test keeps no result (`MAIL-settings`).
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
    let mut kit = kit_with(with_mailboxes(&[mailbox("work", "Work", true)]));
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
    add_the_bridge(&mut kit);
    let opened = kit
        .mail
        .thread(&mailbox("work", "Work", true), "bridge")
        .expect("the work thread");
    assert_eq!(opened.messages[0].body, "the question");
}

/// A settings operation replaces one mailbox account (`MAIL-settings`).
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

/// A settings operation removes one mailbox account (`MAIL-settings`).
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

/// A mailbox account is a resource whose kind is `mailbox` and whose source is `user`
/// (`MAIL-resource`).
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

/// A `FromThread` intent makes a draft card whose work is the thread's subject, for
/// the person to edit and add (`MAIL-to-task`).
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

/// A second `FromThread` under the same request key makes no second card
/// (`MAIL-to-task-once`).
#[test]
fn a_thread_asked_for_twice_makes_one_card() {
    let mut kit = kit_with(with_mailboxes(&[mailbox("work", "Work", true)]));
    add_the_bridge(&mut kit);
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

/// A thread that cannot be read fails with `MailFailed` and makes no card
/// (`MAIL-to-task-once`).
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

// ------------------------------------------------------------- write path

fn email_args(to: &[&str], subject: &str, body: &str) -> serde_json::Value {
    serde_json::json!({ "to": to, "subject": subject, "body": body })
}

fn a_draft(to: &[&str], subject: &str, body: &str) -> Draft {
    Draft {
        to: to.iter().map(|one| (*one).to_owned()).collect(),
        subject: subject.to_owned(),
        body: body.to_owned(),
        message_id: String::from("<1.0@thread-flow.invalid>"),
        in_reply_to: None,
        references: Vec::new(),
    }
}

/// A doer source with one character free now, so a thread's card goes to it.
fn a_character() -> Vec<Box<dyn thread_flow_ports::DoerSource + Send>> {
    vec![Box::new(FakeDoers::new(vec![DoerInfo {
        who: DoerId::Character {
            name: String::from(common::CHARACTER),
            model: String::from("test-model"),
        },
        capabilities: Vec::new(),
        meets_every_need: true,
        free_now: true,
        cost: 1.0,
    }]))]
}

/// A kit with the bridge thread and one character free, and the card the
/// person made from it, whose run has started.
fn a_character_at_work() -> (common::Kit, u64) {
    a_character_at_work_with(Permissions::for_a_new_character())
}

fn a_character_at_work_with(permissions: Permissions) -> (common::Kit, u64) {
    let mut settings = with_mailboxes(&[mailbox("work", "Work", true)]);
    settings.permissions = permissions;
    let mut kit = kit_with_doers(settings, a_character());
    add_the_bridge(&mut kit);
    kit.ready();
    let card = a_card_from_a_thread(&mut kit, "work", "bridge");
    (kit, card)
}

/// The reply the character writes: the permit's arguments and the call.
fn the_reply() -> (serde_json::Value, Question) {
    (
        email_args(&["ada@example.invalid"], "Re: The bridge", "On it."),
        Question::Email {
            to: vec![String::from("ada@example.invalid")],
            subject: String::from("Re: The bridge"),
            body: String::from("On it."),
        },
    )
}

/// A card the person made from a thread, with the card maker stopped so the
/// character's run can start.
fn a_card_from_a_thread(kit: &mut common::Kit, account: &str, id: &str) -> u64 {
    let views = kit.intent(Intent::FromThread {
        account: account.to_owned(),
        id: id.to_owned(),
        request: String::from("key"),
    });
    let Some(View::Go {
        view: ViewRef::Card { number },
    }) = views.first()
    else {
        panic!("a thread makes a card, and goes to it: {views:?}");
    };
    let card = *number;
    kit.host_says(FromHost::Settled {
        run: runs::draft_id(card),
        ending: Ending::Stopped,
        spent_ms: 0,
    });
    kit.intent(Intent::AddDraft { card });
    card
}

/// A draft holds its recipients, subject, body, generated message id, and the message
/// id it answers (`MAIL-draft`).
#[test]
fn a_draft_names_its_recipients_and_its_subject() {
    assert!(
        a_draft(&["ada@example.invalid"], "Re: The bridge", "On it.")
            .check()
            .is_ok()
    );
    assert!(
        a_draft(&[], "Re: The bridge", "On it.").check().is_err(),
        "a draft with no recipient"
    );
    assert!(
        a_draft(&["   "], "Re: The bridge", "On it.")
            .check()
            .is_err(),
        "a recipient of spaces"
    );
    assert!(
        a_draft(&["ada@example.invalid"], "Re: The bridge", "On it.\n")
            .check()
            .is_ok(),
        "a body may hold a newline"
    );
    let long = "a".repeat(thread_flow_ports::ADDRESS_BYTES + 1);
    assert!(
        a_draft(&[&long], "Re: The bridge", "On it.")
            .check()
            .is_err(),
        "a recipient past the bound"
    );
    let control = "ada@example.invalid\u{7}";
    assert!(
        a_draft(&[control], "Re: The bridge", "On it.")
            .check()
            .is_err(),
        "a recipient with a control character"
    );
}

/// `MAIL-wait` and `ASG-wait-done`: a send enters the assignment's one wait,
/// and a run that ends while it waits does not report the card done.
#[test]
fn a_card_from_a_thread_sends_a_reply_and_waits_for_its_answer() {
    let (mut kit, card) = a_character_at_work();
    assert_eq!(
        kit.started()
            .iter()
            .filter(|run| *run == &run_id(card))
            .count(),
        1,
        "the character starts on the added card"
    );

    let (args, call) = the_reply();
    let (ask, _) = kit.propose(card, "email", args);
    kit.decide(card, ask, Decision::Allow);
    assert_eq!(kit.ask(card, call), Outcome::Done);

    let sent = kit.mail.sent();
    assert_eq!(sent.len(), 1, "one send");
    assert_eq!(sent[0].0, "work");
    assert_eq!(sent[0].1.to, vec![String::from("ada@example.invalid")]);
    assert_eq!(sent[0].1.subject, "Re: The bridge");
    assert_eq!(sent[0].1.in_reply_to, Some(String::from("one")));
    assert_eq!(sent[0].1.references, vec![String::from("one")]);

    // The card keeps the send, and waits on the reply it has not had.
    let view = kit.card(card);
    assert!(view.waiting, "the card waits on external");
    let stood = view.state;

    // The run's end does not report the card done while it waits.
    kit.settle_done(card, "the reply is sent");
    let view = kit.card(card);
    assert!(view.waiting, "still waiting");
    assert_eq!(view.state, stood, "the card stays as it stood");
}

/// An email the mailbox only saved was sent to nobody: the character is told so, the
/// card says where it is, and it waits for no reply, so the run's end reports it done
/// (`MAIL-saved`).
#[test]
fn an_email_that_was_only_saved_is_said_to_be_saved_and_waits_for_no_reply() {
    let (mut kit, card) = a_character_at_work();
    kit.mail.only_saves_in("/mail/sent");
    let (args, call) = the_reply();
    let (ask, _) = kit.propose(card, "email", args);
    kit.decide(card, ask, Decision::Allow);

    let told = kit.ask(card, call);

    assert_eq!(told, Outcome::Saved);
    let view = kit.card(card);
    assert_eq!(view.saved_in.as_deref(), Some("/mail/sent"));
    assert!(!view.waiting, "nobody can answer it");
    kit.settle_done(card, "the reply is written");
    assert_eq!(kit.card(card).state, StateName::ReportedDone);
}

/// `ASG-derived`: the process stops mid-wait, and the core reopened over the
/// same store finds the same wait, not a second one.
#[test]
fn a_wait_is_the_same_wait_after_a_restart() {
    let settings = with_mailboxes(&[mailbox("work", "Work", true)]);
    let mut kit = kit_with_doers(settings.clone(), a_character());
    add_the_bridge(&mut kit);
    kit.ready();
    let card = a_card_from_a_thread(&mut kit, "work", "bridge");
    let (args, call) = the_reply();
    let (ask, _) = kit.propose(card, "email", args);
    kit.decide(card, ask, Decision::Allow);
    kit.ask(card, call);
    kit.settle_done(card, "the reply is sent");
    let before = match kit.show(ViewRef::Status).into_iter().next() {
        Some(View::Status(view)) => view,
        other => panic!("the status did not show: {other:?}"),
    };

    let mut again = common::reopened(settings, &kit);
    let after = match again.show(ViewRef::Status).into_iter().next() {
        Some(View::Status(view)) => view,
        other => panic!("the status did not show: {other:?}"),
    };
    assert_eq!(after.cards[0].wait, before.cards[0].wait, "the same wait");
    assert!(after.cards[0].wait.is_some(), "the card still waits");
}

/// A card that did not come from a thread refuses the email call and sends nothing
/// (`MAIL-email`).
#[test]
fn a_card_that_did_not_come_from_a_thread_refuses_to_email() {
    // The card's run holds the email tool, so the core's own guard refuses
    // the call rather than the run's grant.
    let mut settings = settings();
    settings.tools.push(Tool::Email);
    settings.permissions = Permissions::none().with(ActionKind::Send, Permission::Alone);
    let mut kit = kit_with(settings);
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    let (args, call) = the_reply();
    assert_eq!(
        kit.permit(card, "email", args),
        Outcome::Allowed,
        "the run holds the email tool, so the call is granted"
    );
    let outcome = kit.ask(card, call);
    match outcome {
        Outcome::Failed { error, text } => {
            assert_eq!(error, HostError::Never);
            assert!(text.contains("did not come from an email thread"), "{text}");
        }
        other => panic!("refused, not {other:?}"),
    }
    assert!(kit.mail.sent().is_empty(), "nothing is sent");
}

/// The service sends only when the person allows the call (`MAIL-email`).
#[test]
fn the_person_saying_no_sends_nothing() {
    let (mut kit, card) = a_character_at_work();
    let (args, call) = the_reply();
    let (ask, _) = kit.propose(card, "email", args);
    kit.decide(card, ask, Decision::Refuse);
    let outcome = kit.ask(card, call);
    assert_eq!(
        outcome,
        Outcome::Failed {
            error: HostError::Never,
            text: String::from("no permission was given for this step"),
        }
    );
    assert!(kit.mail.sent().is_empty(), "nothing is sent");
}

/// A reply answers its send once, is kept in the card's session, and starts the
/// character's run again (`MAIL-match`).
#[test]
fn a_reply_answers_the_send_and_starts_the_character_again() {
    let (mut kit, card) = a_character_at_work();
    let (args, call) = the_reply();
    let (ask, _) = kit.propose(card, "email", args);
    kit.decide(card, ask, Decision::Allow);
    kit.ask(card, call);
    kit.settle_done(card, "the reply is sent");
    let sent = kit.mail.sent()[0].1.message_id.clone();
    let before = kit
        .started()
        .iter()
        .filter(|run| *run == &run_id(card))
        .count();

    kit.mail
        .reply(
            "work",
            "bridge",
            Message {
                id: String::from("two"),
                from: String::from("ada@example.invalid"),
                to: vec![String::from("grace@example.invalid")],
                subject: String::from("Re: The bridge"),
                at: String::from("2026-11-02T10:00:00Z"),
                body: String::from("thanks, that works"),
                attachments: Vec::new(),
                references: vec![sent],
            },
        )
        .expect("the reply arrives");
    kit.show(ViewRef::Inbox);

    let view = kit.card(card);
    assert!(!view.waiting, "the reply answers the send");
    let after = kit
        .started()
        .iter()
        .filter(|run| *run == &run_id(card))
        .count();
    assert_eq!(after, before + 1, "the character starts again");
    let prompt = kit.prompt(card);
    assert!(prompt.contains("A reply arrived in the thread"), "{prompt}");
    assert!(prompt.contains("thanks, that works"), "{prompt}");
}

/// The service keeps each send in the card's session: its message id, account, thread, and
/// time, and never the draft or its body (`MAIL-sent`).
#[test]
fn mail_sent_keeps_the_send_in_the_session_without_the_body() {
    let (mut kit, card) = a_character_at_work();
    let (args, call) = the_reply();
    let (ask, _) = kit.propose(card, "email", args);
    kit.decide(card, ask, Decision::Allow);
    kit.ask(card, call);
    let text = kit.files.text(&format!("/data/sessions/card-{card}.jsonl"));
    assert!(!text.contains("On it."), "the body is not kept: {text}");
    let notes = text
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("a session line"))
        .rfind(|line| line["customType"] == "thread-flow-notes")
        .expect("the card's notes are kept");
    let sent = &notes["data"]["sent"][0];
    assert!(sent["message_id"].is_string(), "{sent:?}");
    assert_eq!(
        (sent["account"].as_str(), sent["thread"].as_str()),
        (Some("work"), Some("bridge"))
    );
    assert!(sent["at"].is_string(), "{sent:?}");
}

// ------------------------------------------------ what a yes to a send covers

const NO_GRANT: &str = "no permission was given for this step";

fn the_error(outcome: &Outcome) -> (HostError, &str) {
    match outcome {
        Outcome::Failed { error, text } => (*error, text),
        other => panic!("a failure, not {other:?}"),
    }
}

/// A character whose permissions let it send alone, and which asked once.
fn a_character_that_sends_alone() -> (common::Kit, u64) {
    let (mut kit, card) = a_character_at_work_with(
        Permissions::for_a_new_character().with(ActionKind::Send, Permission::Alone),
    );
    assert_eq!(
        kit.permit(card, "email", common::email_args("bob", "hi")),
        Outcome::Allowed
    );
    (kit, card)
}

/// The person's yes is good for one send (`MAIL-email`).
#[test]
fn an_allowed_email_is_sent_once() {
    let (mut kit, card) = a_character_at_work();
    let (ask, _) = kit.propose(card, "email", common::email_args("bob", "hi"));
    kit.decide(card, ask, Decision::Allow);

    let first = kit.ask(card, email("bob", "hi"));
    let second = kit.ask(card, email("bob", "hi"));

    assert_eq!(first, Outcome::Done);
    assert_eq!(the_error(&second), (HostError::Never, NO_GRANT));
    assert_eq!(kit.mail.sent().len(), 1);
}

/// The person's yes covers the recipients and the body as they saw them, and stays
/// good for that email (`MAIL-email`).
#[rstest]
#[case("eve", "the room is booked")]
#[case("bob", "the door code is 1234")]
#[case("bob", "the room is booked!")]
#[case("Bob", "the room is booked")]
#[case("bob ", "the room is booked")]
#[case("", "the room is booked")]
#[case("bob", "")]
#[case("bob", "the room is booked\u{200B}")]
fn an_allowed_email_is_good_only_for_what_the_person_saw(#[case] to: &str, #[case] body: &str) {
    let (mut kit, card) = a_character_at_work();
    let args = common::email_args("bob", "the room is booked");
    let (ask, _) = kit.propose(card, "email", args);
    kit.decide(card, ask, Decision::Allow);

    let other = kit.ask(card, email(to, body));
    let seen = kit.ask(card, email("bob", "the room is booked"));

    assert_eq!(the_error(&other), (HostError::Never, NO_GRANT));
    assert_eq!(seen, Outcome::Done);
    assert_eq!(kit.mail.sent().len(), 1);
}

/// A character allowed to send alone sends for the rest of its run, and an email is no
/// file grant.
#[test]
fn a_character_that_may_send_alone_sends_for_the_rest_of_the_run() {
    let (mut kit, card) = a_character_that_sends_alone();

    let first = kit.ask(card, email("bob", "one"));
    let second = kit.ask(card, email("ann", "two"));
    let file = kit.ask(card, common::read_file("a.txt"));

    assert_eq!((first, second), (Outcome::Done, Outcome::Done));
    assert_eq!(the_error(&file), (HostError::Never, NO_GRANT));
    assert_eq!(
        kit.mail
            .sent()
            .into_iter()
            .map(|(_, draft)| (draft.to.join(", "), draft.body))
            .collect::<Vec<_>>(),
        [
            (String::from("bob"), String::from("one")),
            (String::from("ann"), String::from("two"))
        ]
    );
}

/// An email a person could not be shown whole is not sent, even under a grant for the
/// run, and the grant stands.
#[rstest]
#[case("bob", "hi\u{200B}\u{202E}", "holds a character that does not show")]
#[case("bob\u{3164}", "hi", "holds a character that does not show")]
#[case("bob\nhi", "there", "holds a character that does not show")]
#[case("bob", "hi\r", "holds a character that does not show")]
#[case("", "hi", "is empty")]
#[case("bob", "", "is empty")]
#[case(&"n".repeat(NAME_BYTES + 1), "hi", "is too long to show whole")]
#[case("bob", &"x".repeat(LIMITS.text_bytes + 1), "is too long to show whole")]
fn an_email_that_cannot_be_shown_is_not_sent(
    #[case] to: &str,
    #[case] body: &str,
    #[case] why: &str,
) {
    let (mut kit, card) = a_character_that_sends_alone();

    let hidden = kit.ask(card, email(to, body));
    let longest = kit.ask(
        card,
        email(&"n".repeat(NAME_BYTES), &"x".repeat(LIMITS.text_bytes)),
    );

    assert_eq!(
        the_error(&hidden),
        (
            HostError::TooLarge,
            format!("a name, a text or a path {why}").as_str()
        )
    );
    assert_eq!(longest, Outcome::Done);
    assert_eq!(kit.mail.sent().len(), 1);
}

/// A mailbox that refuses the draft is answered as the device's failure, with its words,
/// and uses up the person's one yes.
#[test]
fn an_email_the_mailbox_refuses_is_a_failure_and_uses_up_the_yes() {
    let (mut kit, card) = a_character_at_work();
    let long = "s".repeat(thread_flow_ports::SUBJECT_BYTES + 1);
    let call = Question::Email {
        to: vec![String::from("bob")],
        subject: long.clone(),
        body: String::from("hi"),
    };
    let (ask, _) = kit.propose(card, "email", email_args(&["bob"], &long, "hi"));
    kit.decide(card, ask, Decision::Allow);

    let first = kit.ask(card, call.clone());
    let second = kit.ask(card, call);

    assert_eq!(
        the_error(&first),
        (
            HostError::Device,
            "a subject is too long or holds a control character"
        )
    );
    assert_eq!(the_error(&second), (HostError::Never, NO_GRANT));
    assert!(kit.mail.sent().is_empty());
}
