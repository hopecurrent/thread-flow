// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the program knows of a provider that its profile does not say: whether
//! its host answers, for which the program makes the one request, and whether
//! there is a key. It sits with the registry rather
//! than in `ports`, because it is the registry's own question and ADR 0009's
//! list of ports does not name it.

use crate::resources::{ProviderProfile, ProviderTest};
use thread_flow_protocol::KeyState;

/// Tests one provider profile against its host.
pub trait ProviderProbe: Send + Sync {
    /// Asks the host for its model list, with no completion.
    ///
    /// # Errors
    ///
    /// Words for a request that could not be made.
    fn test(&self, profile: &ProviderProfile) -> Result<ProviderTest, String>;

    /// Whether the provider has a key, and from where; never the key.
    fn key(&self, profile: &ProviderProfile) -> KeyState;
}
