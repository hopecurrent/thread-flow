// SPDX-License-Identifier: LicenseRef-Proprietary
//! The one command of the walk-through weave (`weaves/walk-through/`,
//! `specs/12-walk-through.md`).
//!
//! A job needs a few facts. The weave asks a person for them one plain
//! question at a time, and this command is its only code: it is handed the
//! record on its standard input and prints the record with the person's
//! last answer read and the next question written.
//!
//! The order is fixed and the code keeps it. [`form`] holds the facts a job
//! wants and the form each answer must have, checked by code whoever read
//! the answer. [`read`] holds the kept prompt and what the small model's
//! reply may be. [`walk`] is one run. [`settings`] names the model, its
//! price, and the caps, in one file of data. [`command`] is the program:
//! the record's text in, the record's text out, over a transport the caller
//! hands in, and [`http`] is that transport over HTTP.

pub mod command;
pub mod form;
pub mod http;
pub mod read;
pub mod settings;
pub mod walk;
