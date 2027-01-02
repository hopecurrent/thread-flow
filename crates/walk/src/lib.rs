// SPDX-License-Identifier: LicenseRef-Proprietary
//! The one command of the walk-through weave (`specs/12-walk-through.md`). It
//! walks one record at a time through the weave's states.
//!
//! A job needs a few facts. The weave asks a person for them one plain
//! question at a time, and this command is its only code: it is handed the
//! record on its standard input and prints the record with the person's
//! last answer read and the next question written.
//!
//! The model reads every answer, and code keeps it honest. [`form`] holds
//! the facts a job wants and the form each value must have, checked by code
//! whatever the model gave. [`find`] lists the paths an answer could mean,
//! so the model picks among things that exist. [`job`] reads the jobs a
//! record may be walked through. [`read`] holds the two kept prompts and
//! what the model's reply may be. [`walk`] is one run. [`settings`] names
//! the model, its price, and the caps, in one file of data. [`command`] is
//! the program: the record's text in, the record's text out, over a
//! transport the caller hands in, and [`http`] is that transport over HTTP.

pub mod ask;
mod call;
pub mod command;
pub mod find;
pub mod form;
pub mod http;
pub mod job;
pub mod read;
pub mod settings;
pub mod walk;
