// SPDX-License-Identifier: LicenseRef-Proprietary
//! Why a call ended without a turn. The reason travels as a kind, so a caller
//! can fall back on one kind and stop on another.

use std::time::Duration;

/// Why a call ended without a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// The host asked to be tried again, as a limit or a passing fault.
    Retryable {
        /// The words.
        why: String,
        /// How long the host asks a caller to wait first, when it says.
        after: Option<Duration>,
    },
    /// The key's quota is spent, or the account's limit reached.
    Quota(String),
    /// The host answered with no text and no tool call, such as a reasoning
    /// model that spent its whole token cap on reasoning. The same call is
    /// likely to answer the same way.
    Empty(String),
    /// The messages do not fit the model's window.
    ContextTooLarge(String),
    /// The host refused this request and will refuse it again.
    Refused(String),
    /// The fault is thread-flow's own, such as a profile the list does not hold.
    Fatal(String),
}

impl Failed {
    /// A failure worth trying again, from a host that names no wait.
    #[must_use]
    pub fn passing(why: impl Into<String>) -> Failed {
        Failed::Retryable {
            why: why.into(),
            after: None,
        }
    }

    /// The words for the person, or for the log.
    #[must_use]
    pub fn why(&self) -> &str {
        match self {
            Failed::Retryable { why, .. }
            | Failed::Quota(why)
            | Failed::Empty(why)
            | Failed::ContextTooLarge(why)
            | Failed::Refused(why)
            | Failed::Fatal(why) => why,
        }
    }

    /// Whether trying the same call again may answer.
    #[must_use]
    pub fn again_may_answer(&self) -> bool {
        matches!(self, Failed::Retryable { .. })
    }
}
