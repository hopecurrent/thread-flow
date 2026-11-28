// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the inside needs from the outside, and nothing more: one trait per
//! outside thing, with the messages that cross it. No implementations live
//! here; each one stays in the crate that uses it
//! (`design/decisions/0009-parts-are-named-for-what-they-answer.md`).

pub mod host;
