// SPDX-License-Identifier: LicenseRef-Proprietary
//! The notification seam's fake re-exported, so a test that builds its world
//! from the testkit finds it here (`NOTIFY-*` in `specs/03-service.md`).

pub use thread_flow_ports::notify::{FREE_RULE, Free, NOTICES_MOST, Notice, Notify};
pub use thread_flow_service::fakes::FakeNotify;
