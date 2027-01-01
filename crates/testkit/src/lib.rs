// SPDX-License-Identifier: LicenseRef-Proprietary
//! How the tests see the world (`design/decisions/0009-parts-are-named-for-
//! what-they-answer.md`): [`scenario`] is a list of events and the device it
//! starts on, played into a core over the fakes.
//!
//! This crate is a dev-dependency and never ships. The other test scenery the
//! decision names — `fakes`, `tape`, and `dump` — still has runtime users, so
//! it stays in the crates that use it.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "testkit is test support and a dev-dependency, never in the shipped binary; its fakes fail loudly (ADR 0016)"
)]

pub mod folder;
pub mod folder_contract;
pub mod hub;
pub mod knowledge;
pub mod notify;
pub mod place;
pub mod program;
pub mod questions;
pub mod scaffold;
/// The knowledge seam's fake under its plural name.
pub mod knowledge_bases {
    pub use crate::knowledge::*;
}
/// The fake folder seam under its plural name.
pub mod folders {
    pub use crate::folder::*;
}
pub mod scenario;
pub mod shown;
pub mod weave;
pub mod weave_contract;

pub use folder::{FakeFolder, FakeFolders, FakeForge, FakePlaces, Trouble};
pub use knowledge::{FakeBases, FakeIndex, FakeKnowledge};
pub use notify::FakeNotify;
pub use weave::FakeWeave;
