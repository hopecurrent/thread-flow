// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the inside needs from the outside, and nothing more: one trait per
//! outside thing, with the messages that cross it. No implementations live
//! here; each one stays in the crate that uses it
//! (`design/decisions/0009-parts-are-named-for-what-they-answer.md`).

pub mod host;
pub mod knowledge;
pub mod mail;
pub mod notify;
pub mod place;
pub mod port;
pub mod store;
pub mod weave;

pub use host::{PartDraft, ProposalDraft};
pub use knowledge::{
    FolderIndex, FolderRev, Hit, IndexCondition, IndexKind, IndexRun, IndexState, IndexedFolder,
    Knowledge, KnowledgeBases, KnowledgeIndex, KnowledgePort, Lines, Rev, State,
};
pub use mail::{
    ADDRESS_BYTES, Draft, Mail, MailAccount, MailKind, Message, SUBJECT_BYTES, Thread,
    ThreadSummary,
};
pub use notify::{FREE_RULE, Free, NOTICES_MOST, Notice, Notify};
pub use place::{
    Committed, Cursor, Folder, FolderPort, Folders, Forge, Head, Location, Merge, Place, Places,
    Sha, place_name,
};
pub use port::{
    Clock, DoerId, DoerInfo, DoerSource, Files, Landed, ModelHost, Runner, Slots, Source,
};
pub use store::Store;
pub use weave::{Weave, WeaveError};
