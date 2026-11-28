// SPDX-License-Identifier: LicenseRef-Proprietary
//! Testing a provider profile against its host: the registry asks this of the
//! program, which makes the one request. It sits with the registry rather
//! than in `ports`, because it is the registry's own question and ADR 0009's
//! list of ports does not name it.

use crate::resources::{ProviderProfile, ProviderTest};

/// Tests one provider profile against its host.
pub trait ProviderProbe: Send + Sync {
    /// Asks the host for its model list, with no completion.
    ///
    /// # Errors
    ///
    /// Words for a request that could not be made.
    fn test(&self, profile: &ProviderProfile) -> Result<ProviderTest, String>;
}
