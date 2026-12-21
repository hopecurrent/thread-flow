// SPDX-License-Identifier: LicenseRef-Proprietary
//! A command made runnable (`design/seams/system.md`, "What it offers").
//! Whether a file is asked to carry a mark before it runs is the system's
//! own; what a caller needs is that the file at a path is a command this
//! system runs.

use std::io;
use std::path::Path;

use crate::this;

/// Makes the command at `path` runnable as this system runs a program: on
/// Unix a file whose name holds no dot, as `leaves/read-issue` or
/// `lib/ask-model`, is given mode 0755; a file whose name holds a dot is data,
/// and its mode is left as it is. On Windows a file is run by its name's
/// ending, so nothing is asked of it and nothing changes.
///
/// # Errors
///
/// When the device refuses the change of mode.
pub fn mark_runnable(path: &Path) -> io::Result<()> {
    this::mark_runnable(path)
}
