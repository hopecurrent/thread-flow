// SPDX-License-Identifier: LicenseRef-Proprietary
//! What differs by operating system, in one part
//! (`design/decisions/0025-what-differs-by-system-is-one-part.md`,
//! `design/seams/system.md`). Outside this crate no source names a system.
//!
//! Each thing here is named for what its caller needs, never for how a
//! system does it:
//!
//! - [`Tree`]: a command started so that all it starts ends with it;
//! - [`asked_to_stop`]: the wait until this program is asked to stop;
//! - [`make_private_file`], [`make_private_folder`], [`is_private`]: a file
//!   only this account reads, made so, and whether one is;
//! - [`known`]: a process known again, by its id;
//! - [`find_program`]: a `PATH` taken apart, and a program found on it.
//!
//! What is the same on every system is written once, here and in the
//! modules beside it. What differs is in the system's own file, which has one
//! function for each need with one signature; a system with no file does not
//! compile.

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

mod known;
mod path;
mod private;
mod stop;
mod tree;

pub use known::{Known, known};
pub use path::find_program;
pub use private::{how_to_make_private, is_private, make_private_file, make_private_folder};
pub use stop::asked_to_stop;
pub use tree::Tree;
