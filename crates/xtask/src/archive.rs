// SPDX-License-Identifier: LicenseRef-Proprietary
//! How a release's asset is packed, and the one file taken out of it
//! (`WEAVE-pin`, `specs/11-weaves.md`; ADR 0022). Which packing a machine's
//! asset has is [`crate::machine`]'s to say.

/// How an asset is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packing {
    /// A tar archive compressed with gzip.
    TarGz,
}

impl Packing {
    /// The ending of an asset's name packed this way, with its dot.
    #[must_use]
    pub fn ending(self) -> &'static str {
        match self {
            Packing::TarGz => ".tar.gz",
        }
    }
}
