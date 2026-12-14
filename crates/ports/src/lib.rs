// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the inside needs from the outside, and nothing more: one trait per
//! outside thing, with the messages that cross it. No implementations live
//! here; each one stays in the crate that uses it
//! (`design/decisions/0009-parts-are-named-for-what-they-answer.md`).

pub mod folder;
pub mod host;
pub mod knowledge;
pub mod mail;
pub mod notify;
pub mod port;
pub mod store;
pub mod weave;

/// The folder seam under its other names, for a caller that asks the seam by
/// a different word.
pub mod forge {
    pub use crate::folder::*;
}

/// The folder seam under its plural name.
pub mod folders {
    pub use crate::folder::*;
}

/// The folder seam named for the places it hands out.
pub mod places {
    pub use crate::folder::*;
}

pub use folder::{
    Committed, Cursor, Fact, Folder, FolderPort, Folders, Forge, Head, Location, Merge, Place,
    Places, Sha, place_name,
};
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
pub use port::{
    Banty, Clock, DoerId, DoerInfo, DoerSource, Files, Landed, ModelHost, Runner, Slots, Source,
};
pub use store::Store;
pub use weave::{Weave, WeaveError};
