// SPDX-License-Identifier: LicenseRef-Proprietary
//! The server: the process that hosts the service and serves the screens.
//! [`http`] answers the screens, and the modules beside it are the process
//! host: it fills the ports with the device's real things, starts and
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
pub mod design_loop;
pub mod disk;
pub mod doers;
pub mod dump;
pub mod env_file;
pub mod folder;
mod git;
/// The folder adapter under its plural name.
pub mod folders {
    pub use crate::folder::*;
}
pub mod http;
pub mod inference;
pub mod inner;
pub mod leftover;
pub mod log;
pub mod model_door;
pub mod model_host;
pub mod models;
pub mod notify;
pub mod own_words;
pub mod places;
pub mod recording;
pub mod registry;
pub mod run;
pub mod runner;
pub mod sandbox;
pub mod source;
pub mod stol;
pub mod strands;
pub mod supervisor;
pub mod tapes;
pub mod threading;
pub mod trace;
pub mod try_knowledge;
pub mod weave;
pub mod weave_check;
pub mod weave_runs;
pub mod writer;
