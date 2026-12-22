// SPDX-License-Identifier: LicenseRef-Proprietary
//! A process's ending, as this system tells it (`design/seams/system.md`).
//! A command that could not be launched has no ending of its own; the part
//! gives a status that reads as a failure, so a caller never takes a launch
//! that did not happen for a clean run.
//!
//! What differs by system is where a raw status holds the exit code: Unix
//! reads a wait status, whose low byte is the signal and whose second byte
//! is the exit code; Windows reads the process's exit code itself. Both
//! readings are answered here, on every system, so a test names both without
//! naming a system (`design/decisions/0009-parts-are-named-for-what-they-answer.md`).

use std::process::ExitStatus;

/// The raw status a command that could not be launched reads as: `1 << shift`,
/// a process that exited with code 1, where `shift` is how far the exit code
/// sits from the low end of the status. Unix shifts by 8, because the low
/// byte of a wait status is the signal; Windows shifts by 0, because the
/// status is the code. Pure: it calls no system, so a test answers both
/// shifts on any system.
#[must_use]
pub(crate) fn raw_failure(shift: u32) -> i32 {
    1 << shift
}

/// How far this system's raw statuses hold the exit code from the low end.
#[cfg(unix)]
const SHIFT: u32 = 8;
#[cfg(windows)]
const SHIFT: u32 = 0;

/// A status for a command that could not be launched: it reads as one that
/// ended with code 1, so a failed launch is never taken for success.
/// `ExitStatus::default()` is success, so a caller must not use it here.
#[must_use]
pub fn failed_status() -> ExitStatus {
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt as _;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt as _;
    ExitStatus::from_raw(raw_failure(SHIFT) as _)
}

#[cfg(test)]
mod tests {
    use super::{failed_status, raw_failure};

    /// The raw status a failed launch reads as, pinned for both systems'
    /// readings: a wait status whose second byte is the exit code, and the
    /// exit code itself. A shift the wrong way gives zero, which reads as a
    /// clean run, so the value is asserted, not merely that it differs.
    #[test]
    fn a_failed_launch_reads_as_code_one_in_either_encoding() {
        // Unix: the low byte is the signal (0), the second byte the code (1).
        assert_eq!(raw_failure(8), 1 << 8);
        // Windows: the status is the exit code itself.
        assert_eq!(raw_failure(0), 1);
    }

    /// The status the part gives for a launch that did not happen is not a
    /// success: `ExitStatus::default()` is, and a caller must never take a
    /// launch that did not happen for a clean run. The code is pinned too,
    /// so a status that reads as a failure for the wrong reason still fails.
    #[test]
    fn a_failed_launch_is_not_a_success() {
        let status = failed_status();
        assert!(!status.success());
        assert_eq!(status.code(), Some(1));
    }
}
