// SPDX-License-Identifier: LicenseRef-Proprietary
//! The command line of `specs/02-command-line-program.md`: [`command`] reads
//! one command line, [`run`] runs it against a store and gives what to print,
//! and the `thread-flow-cli` program wires the two together.
//!
//! The design is in `design/`; the tooling that checks this crate is in
//! `crates/xtask`.

pub mod command;
pub mod run;
