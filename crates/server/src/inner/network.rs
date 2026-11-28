// SPDX-License-Identifier: LicenseRef-Proprietary
//! Each HTTP request a model call makes, told to the program as it ends, for
//! the `--network` log.
//! [`crate::inference::Over`] tells it: the method, the server, the path with
//! no query string, the status, and the time. It never reads a header or a
//! body.

use std::time::Instant;

/// One HTTP request a model made, as the log says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    /// The request's method.
    pub method: String,
    /// The server's name or address.
    pub host: String,
    /// The server's port.
    pub port: u16,
    /// The path, with no query string.
    pub path: String,
    /// The answer's status, when one came.
    pub status: Option<u16>,
    /// The time from the request's start to its answer's head, or to its
    /// failure, in milliseconds.
    pub ms: u64,
    /// The kind of error, when the request failed.
    pub error: Option<String>,
}

/// What the log says of a request to `uri` by `method` that ended in
/// `status` or `error`, `at` its start. A request whose address did not parse
/// is logged as going to `nowhere`.
#[must_use]
pub fn sent(
    method: &str,
    uri: Option<&reqwest::Url>,
    status: Option<u16>,
    error: Option<String>,
    at: Instant,
) -> Sent {
    Sent {
        method: method.to_owned(),
        host: uri
            .and_then(reqwest::Url::host_str)
            .unwrap_or("nowhere")
            .to_owned(),
        port: uri
            .and_then(reqwest::Url::port_or_known_default)
            .unwrap_or(80),
        path: uri.map(reqwest::Url::path).unwrap_or("/").to_owned(),
        status,
        ms: u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX),
        error,
    }
}
