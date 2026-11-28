// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A resource's kind words (`specs/06-resources.md`, `RES-store`).

use thread_flow_domain::resource::Kind;

#[test]
fn a_mailbox_is_a_kind_the_store_reads_and_writes() {
    assert_eq!(Kind::named("mailbox"), Ok(Kind::Mailbox));
    assert_eq!(Kind::Mailbox.word(), "mailbox");
}
