// SPDX-License-Identifier: LicenseRef-Proprietary
//! thread-flow's core: every rule and every record, as a library with a port
//! for everything outside it. The program around it
//! fills the ports; the tests fill them with the fakes in [`fakes`].
//!
//! The task model is the `thread-flow` package at the repo's root, which this
//! crate builds on (`specs/01-domain.md`).
#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::panic,
        reason = "a unit test fails loudly; the deny covers the shipped build and this allow is only in the test build (ADR 0016)"
    )
)]
#![deny(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

pub mod assignments;
pub mod attention;
pub mod auditor;
/// The auditor under the seam's shorter name.
pub use auditor as audit;
pub mod calls;
pub mod card_memory;
pub mod cards;
pub mod characters;
pub mod context;
pub mod core;
pub mod dealer;
pub mod dispatch;
pub mod doer_sources;
pub mod doers;
pub mod drafts;
pub mod first;
/// Folders as resources under the seam's name.
pub mod folder {
    pub use crate::resources::{Folder, Merge, MergePolicy, place_root_of};
}
/// Folders as resources under their plural name.
pub mod folders {
    pub use crate::resources::{Folder, Merge, MergePolicy, place_root_of};
}
pub mod fakes;
pub mod knowledge;
pub mod look_up;
/// Knowledge bases under their plural name.
pub mod knowledge_bases {
    pub use crate::knowledge::*;
}
pub mod mail;
pub mod model_table;
pub mod outside;
pub mod permissions;

/// The outside's event type, as the core takes it (`OUT-event`).
pub use thread_flow_ports::folder::{OutsideEvent, OutsideKind};
pub mod practice;
pub mod probe;
pub mod resources;
pub mod roles;
pub mod runs;
pub mod search;
pub mod sessions;
pub mod settings;
pub mod summary;
pub mod tape;
pub mod weave_list;
pub mod weave_reading;
pub mod weave_view;
pub mod weaves;
