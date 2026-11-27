// SPDX-License-Identifier: LicenseRef-Proprietary
//! The hub: `thread-flow-core` behind one composition root. It fills the
//! core's ports with the device's real things, starts and supervises the model
//! host, and listens on the protocol.

pub mod actor;
pub mod args;
pub mod disk;
pub mod doers;
pub mod dump;
pub mod http;
pub mod inference;
pub mod inner;
pub mod log;
pub mod mail;
pub mod model_host;
pub mod models;
pub mod places;
pub mod registry;
pub mod relay;
pub mod run;
pub mod runner;
pub mod sandbox;
pub mod source;
pub mod strands;
pub mod tapes;
pub mod trace;
pub mod writer;
