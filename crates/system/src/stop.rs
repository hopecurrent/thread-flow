// SPDX-License-Identifier: LicenseRef-Proprietary
//! The wait until this program is asked to stop (`design/seams/system.md`,
//! "Asked to stop"; `WEAVE-stop-signal`, `specs/11-weaves.md`). The listening
//! is tokio's; which requests count is the system's own.

use std::future::Future;
use std::io;

use crate::this;

/// Starts to listen for each request this system sends a program to stop,
/// and answers a wait that ends once one came. The listening starts here,
/// so a request that comes after this returned is heard, even before the
/// wait is awaited.
///
/// # Errors
///
/// When the system does not let the program listen.
pub fn asked_to_stop() -> io::Result<impl Future<Output = ()> + Send + 'static> {
    this::asked_to_stop()
}
