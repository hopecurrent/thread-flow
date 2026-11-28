// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the inside needs from the outside, and nothing more: one trait per
//! outside thing, with the messages that cross it. No implementations live
//! here; each one stays in the crate that uses it
//! (`design/decisions/0009-parts-are-named-for-what-they-answer.md`).

pub mod host;
pub mod mail;
pub mod port;
pub mod store;

pub use host::PartDraft;
pub use mail::{
    ADDRESS_BYTES, Draft, Mail, MailAccount, MailKind, Message, SUBJECT_BYTES, Thread,
    ThreadSummary,
};
pub use port::{
    Banty, Clock, DoerId, DoerInfo, DoerSource, Files, Landed, ModelHost, Runner, Slots, Source,
};
pub use store::Store;
