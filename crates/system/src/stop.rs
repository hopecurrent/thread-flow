// SPDX-License-Identifier: LicenseRef-Proprietary
//! The requests this program gets to stop (`design/seams/system.md`, "Asked
//! to stop"). The listening is tokio's; which requests count is the
//! system's own.

use std::io;

use crate::this;

/// What a wait for the next request to stop ended with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The system asked this program to stop.
    AskedToStop,
    /// The system passes no more requests on: no request can be heard from
    /// here on, and none was. The program was not asked to stop.
    ListeningEnded,
}

/// The requests this system sends this program to stop, heard since
/// [`asked_to_stop`] returned.
#[derive(Debug)]
pub struct StopRequests(this::Requests);

impl StopRequests {
    /// Waits for the next request to stop. A request that came while
    /// nothing waited is answered at once, so a caller that waits again
    /// after the first hears a second; two that came close together may be
    /// heard as one.
    pub async fn next(&mut self) -> Heard {
        self.0.next().await
    }
}

/// Starts to listen for each request this system sends a program to stop:
/// on Unix the interrupt, SIGTERM and SIGHUP; on Windows Ctrl-C, Ctrl-Break,
/// the console closing, a log-off and a shut-down, as far as Windows passes
/// them to this program (`design/seams/system.md`, "Known differences"). The
/// listening starts here, so a request that comes after this returned is
/// heard, even before [`StopRequests::next`] is awaited.
///
/// # Errors
///
/// When the system does not let the program listen: then no request to
/// stop can be heard, and the program was not asked to stop.
pub fn asked_to_stop() -> io::Result<StopRequests> {
    this::Requests::listen().map(StopRequests)
}
