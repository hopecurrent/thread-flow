// SPDX-License-Identifier: LicenseRef-Proprietary
//! The mail port and the messages over it: one mailbox account, its
//! normalized threads and messages, and the operations an adapter fills
//! (`specs/07-channels.md`, ADR 0002).

use serde::{Deserialize, Serialize};
use thread_flow_domain::resource::{check_id, check_name};

/// The longest mailbox address or participant.
pub const ADDRESS_BYTES: usize = 320;

/// The longest subject.
pub const SUBJECT_BYTES: usize = 400;

/// How a mailbox is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MailKind {
    /// A folder of Maildir files on this device.
    Maildir,
    /// An IMAP host.
    Imap,
}

/// One mailbox the person connected.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MailAccount {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub label: String,
    /// The address it belongs to.
    pub address: String,
    /// How it is reached.
    pub kind: MailKind,
    /// The Maildir folder, for [`MailKind::Maildir`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The IMAP host, for [`MailKind::Imap`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The IMAP port, for [`MailKind::Imap`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// The IMAP user, for [`MailKind::Imap`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// The environment variable holding the IMAP password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_env: Option<String>,
    /// The folder to read; `INBOX` for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Whether the person allows it.
    #[serde(default = "yes")]
    pub enabled: bool,
}

/// One thread in a mailbox, as the Inbox lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadSummary {
    /// Its stable external id.
    pub id: String,
    /// The subject a person reads.
    pub subject: String,
    /// Everyone in the thread, in order.
    pub participants: Vec<String>,
    /// When the latest message arrived, RFC 3339, UTC.
    pub at: String,
    /// How many messages it holds.
    pub messages: usize,
    /// Whether the latest message is unread.
    pub unread: bool,
}

/// One thread and every message it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    /// Its stable external id.
    pub id: String,
    /// The subject a person reads.
    pub subject: String,
    /// Everyone in the thread, in order.
    pub participants: Vec<String>,
    /// Its messages, oldest first.
    pub messages: Vec<Message>,
}

/// One message in a thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Its external id, such as a Message-ID or a file's name.
    pub id: String,
    /// The sender.
    pub from: String,
    /// The recipients.
    pub to: Vec<String>,
    /// The subject as the message states it.
    pub subject: String,
    /// When it arrived, RFC 3339, UTC.
    pub at: String,
    /// Its text body, with no markup.
    pub body: String,
    /// Its attachments, by name.
    pub attachments: Vec<String>,
    /// The message ids its `References` and `In-Reply-To` headers name, so a
    /// reply can be matched to the message it answers.
    #[serde(default)]
    pub references: Vec<String>,
}

/// One reply a character wrote, ready to send.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    /// The recipients.
    pub to: Vec<String>,
    /// The subject.
    pub subject: String,
    /// The text body.
    pub body: String,
    /// The message id the core generated for it.
    pub message_id: String,
    /// The message id it answers, when it answers one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    /// The thread's message ids, oldest first, for the `References` header.
    #[serde(default)]
    pub references: Vec<String>,
}

impl Draft {
    /// Checks the draft's shape.
    ///
    /// # Errors
    ///
    /// One sentence for the first part that does not fit.
    pub fn check(&self) -> Result<(), String> {
        if self.to.is_empty() {
            return Err(String::from("a draft needs at least one recipient"));
        }
        for to in &self.to {
            if to.trim().is_empty() || to.len() > ADDRESS_BYTES || to.chars().any(char::is_control)
            {
                return Err(String::from(
                    "a recipient is empty, too long, or holds a control character",
                ));
            }
        }
        if self.subject.len() > SUBJECT_BYTES || self.subject.chars().any(char::is_control) {
            return Err(String::from(
                "a subject is too long or holds a control character",
            ));
        }
        if self.message_id.trim().is_empty() || self.message_id.chars().any(char::is_control) {
            return Err(String::from(
                "a message id is empty or holds a control character",
            ));
        }
        Ok(())
    }
}

/// What became of a draft an account took (`MAIL-send`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// It went to its recipients, who may answer.
    Sent,
    /// It is in this folder on the device, and nobody was sent anything.
    Saved {
        /// The folder.
        folder: String,
    },
}

/// The mail port: an adapter reads the person's mailbox.
pub trait Mail: Send + Sync {
    /// Every thread in `account`, latest first.
    ///
    /// # Errors
    ///
    /// Words for a mailbox that cannot be read.
    fn threads(&self, account: &MailAccount) -> Result<Vec<ThreadSummary>, String>;

    /// One thread and every message it holds.
    ///
    /// # Errors
    ///
    /// Words for a mailbox that cannot be read or a thread that is not there.
    fn thread(&self, account: &MailAccount, id: &str) -> Result<Thread, String>;

    /// Whether the account answers, in one line.
    ///
    /// # Errors
    ///
    /// Words for an account that cannot be reached.
    fn test(&self, account: &MailAccount) -> Result<String, String>;

    /// Takes one draft, and answers whether it was sent or only saved.
    ///
    /// # Errors
    ///
    /// Words for an account that can do neither, or a draft that does not fit.
    fn send(&self, account: &MailAccount, draft: &Draft) -> Result<Delivery, String>;
}

impl MailAccount {
    /// Checks the account's shape.
    ///
    /// # Errors
    ///
    /// One sentence for the first part that does not fit.
    pub fn check(&self) -> Result<(), String> {
        check_id(&self.id).map_err(|err| err.to_string())?;
        check_name(&self.label).map_err(|err| err.to_string())?;
        if self.address.trim().is_empty()
            || self.address.len() > ADDRESS_BYTES
            || self.address.chars().any(char::is_control)
        {
            return Err(String::from(
                "a mailbox address is empty, too long, or holds a control character",
            ));
        }
        match self.kind {
            MailKind::Maildir => {
                if self.path.as_deref().is_none_or(str::is_empty) {
                    return Err(String::from("a Maildir account needs a folder"));
                }
            }
            MailKind::Imap => {
                if self.host.as_deref().is_none_or(str::is_empty) {
                    return Err(String::from("an IMAP account needs a host"));
                }
                if self.port.is_none_or(|port| port == 0) {
                    return Err(String::from("an IMAP account needs a port from 1 to 65535"));
                }
                if self.user.as_deref().is_none_or(str::is_empty) {
                    return Err(String::from("an IMAP account needs a user"));
                }
                if let Some(name) = &self.key_env
                    && !env_name(name)
                {
                    return Err(format!(
                        "the environment variable {name:?} is not uppercase letters, digits, and _"
                    ));
                }
            }
        }
        Ok(())
    }

    /// The folder to read.
    #[must_use]
    pub fn folder(&self) -> &str {
        self.folder.as_deref().unwrap_or("INBOX")
    }

    /// The account as JSON for the store.
    ///
    /// # Errors
    ///
    /// Words for an account the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("a mailbox as JSON: {err}"))
    }

    /// The account a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not a mailbox, or a mailbox that does not fit.
    pub fn from_json(text: &str) -> Result<MailAccount, String> {
        let account: MailAccount =
            serde_json::from_str(text).map_err(|err| format!("a mailbox's JSON: {err}"))?;
        account.check()?;
        Ok(account)
    }
}

fn yes() -> bool {
    true
}

fn env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}
