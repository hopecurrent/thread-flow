// SPDX-License-Identifier: LicenseRef-Proprietary
//! A process's ending, as this system tells it (`design/seams/system.md`).
//! A command that could not be launched has no ending of its own; the part
//! gives a status that reads as a failure, so a caller never takes a launch
//! that did not happen for a clean run.

use std::process::ExitStatus;

use crate::this;

/// A status for a command that could not be launched: it reads as one that
/// ended with code 1, so a failed launch is never taken for success.
/// `ExitStatus::default()` is success, so a caller must not use it here.
#[must_use]
pub fn failed_status() -> ExitStatus {
    this::failed_status()
}
