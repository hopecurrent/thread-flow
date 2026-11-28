// SPDX-License-Identifier: LicenseRef-Proprietary
//! The server's read side: [`screen`] is the view a person sees, [`page`]
//! draws it as one page, and [`serve`] answers HTTP with either
//! (`specs/03-the-core.md`, `CORE-screen` and `CORE-views`).
//!
//! The process host joins this crate in the rename of the rest
//! (`design/decisions/0009-parts-are-named-for-what-they-answer.md`).

pub mod page;
pub mod screen;
pub mod serve;
