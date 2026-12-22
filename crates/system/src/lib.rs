// SPDX-License-Identifier: LicenseRef-Proprietary
//! What differs by operating system, in one part
//! (`design/decisions/0025-what-differs-by-system-is-one-part.md`,
//! `design/seams/system.md`). Outside this crate no source names a system.
//!
//! Each thing here is named for what its caller needs, never for how a
//! system does it:
//!
//! - [`Tree`]: a command started so that all it starts ends with it;
//! - [`asked_to_stop`]: each request this program gets to stop, as it
//!   comes, and whether requests can still be heard;
//! - [`make_private_file`], [`make_private_folder`],
//!   [`make_new_private_folder`], [`open_private_file`], [`is_private`]: a
//!   file or a folder only this account reads, made so, opened only when it
//!   is so, and whether one is; [`NotPrivate`] says why one is not, and
//!   [`Cause`] what kind of why;
//! - [`known`]: a process known again, by its id;
//! - [`find_program`], [`program_file_name`]: a `PATH` taken apart and a
//!   program found on it, and the name of a program's file;
//! - [`name_holds`]: whether a file's name can hold a mark;
//! - [`mark_runnable`]: a file made a command, to run as this system runs
//!   one;
//! - [`this_machine`]: the system this program was built for, as a
//!   [`System`], and its processor;
//! - [`local_offset`]: how far this device's local time stands from UTC;
//! - [`app_data_folder`]: where this system keeps a person's data of apps;
//! - [`real_path`]: a path made real, in the form this system's programs
//!   read;
//! - [`kept_names`], [`kept_environment`]: what a program started here needs
//!   of the environment to run, and nothing more;
//! - [`failed_status`]: a status for a command that could not be launched,
//!   so a caller never takes a launch that did not happen for a clean run.
//!
//! What is the same on every system is written once, here and in the
//! modules beside it. What differs is in the system's own file, which has one
//! function for each need with one signature; a system with no file does not
//! compile.

// `unsafe` is denied in the whole part, and allowed only on the module of
// the Windows file that calls Windows, where each block says why it is
// sound (`design/decisions/0026-the-windows-file-calls-windows-itself.md`).
// The manifest says the same; this says it where the code is read.
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks,
    clippy::multiple_unsafe_ops_per_block
)]

#[cfg(unix)]
#[path = "unix.rs"]
mod this;

#[cfg(windows)]
#[path = "windows.rs"]
mod this;

#[cfg(not(any(unix, windows)))]
compile_error!(
    "thread-flow-system has no file for this operating system: \
     `design/seams/system.md` says what one must offer"
);

mod data;
mod environment;
mod known;
mod local;
mod machine;
mod path;
mod private;
mod real;
mod runnable;
mod status;
mod stop;
mod tree;

pub use data::app_data_folder;
pub use environment::{kept_environment, kept_names};
pub use known::{Known, known};
pub use local::local_offset;
pub use machine::{Machine, System, this_machine};
pub use path::{find_program, name_holds, program_file_name};
pub use private::{
    Cause, NotPrivate, is_private, make_new_private_folder, make_private_file, make_private_folder,
    open_private_file,
};
pub use real::real_path;
pub use runnable::mark_runnable;
pub use status::failed_status;
pub use stop::{Heard, StopRequests, asked_to_stop};
pub use tree::Tree;
