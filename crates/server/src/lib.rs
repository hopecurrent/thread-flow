// SPDX-License-Identifier: LicenseRef-Proprietary
//! The server: the process that hosts the service and serves the screens.
//! [`screen`] is the view a person sees, [`page`] draws it as one page,
//! [`serve`] answers HTTP with either, and the modules beside them are the
//! process host: it fills the ports with the device's real things, starts and
//! supervises the model host, and listens on the protocol
//! (`design/decisions/0009-parts-are-named-for-what-they-answer.md`).
#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::panic,
        reason = "a unit test fails loudly; the deny covers the shipped build and this allow is only in the test build (ADR 0016)"
    )
)]

pub mod actor;
pub mod args;
pub mod asking;
pub mod disk;
pub mod doers;
pub mod dump;
pub mod folder;
mod git;
/// The folder adapter under its plural name.
pub mod folders {
    pub use crate::folder::*;
}
pub mod http;
pub mod inference;
pub mod inner;
pub mod knowledge;
pub mod leftover;
pub mod log;
pub mod model_host;
pub mod models;
pub mod notify;
pub mod page;
pub mod places;
pub mod registry;
pub mod relay;
pub mod run;
pub mod runner;
pub mod sandbox;
pub mod screen;
pub mod serve;
pub mod source;
pub mod stol;
pub mod strands;
pub mod supervisor;
pub mod tapes;
pub mod threading;
pub mod trace;
pub mod weave;
pub mod weave_runs;
pub mod writer;
