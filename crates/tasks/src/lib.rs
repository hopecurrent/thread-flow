// SPDX-License-Identifier: LicenseRef-Proprietary
//! thread-flow: the task model.
//!
//! The command line is `thread-flow-cli` in `crates/cli`. The design is in
//! `design/`; the tooling that checks this crate is in `crates/xtask`.

pub mod commitment;
pub mod derived;
pub mod entry;
pub mod graph;
pub mod needs;
pub mod page;
pub mod resource;
pub mod screen;
pub mod scripts;
pub mod serve;
pub mod spend;
pub mod store;
pub mod task;
pub mod usage;
