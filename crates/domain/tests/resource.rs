// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A resource's kind words (`specs/06-resources.md`, `RES-store`).

use thread_flow_domain::resource::{BadResource, Kind};

#[test]
fn a_mailbox_is_a_kind_the_store_reads_and_writes() {
    assert_eq!(Kind::named("mailbox"), Ok(Kind::Mailbox));
    assert_eq!(Kind::Mailbox.word(), "mailbox");
}

#[test]
fn a_folder_is_a_kind_the_store_reads_and_writes() {
    assert_eq!(Kind::named("folder"), Ok(Kind::Folder));
    assert_eq!(Kind::Folder.word(), "folder");
}

#[test]
fn a_knowledge_base_is_a_kind_the_store_reads_and_writes() {
    assert_eq!(Kind::named("knowledge"), Ok(Kind::Knowledge));
    assert_eq!(Kind::Knowledge.word(), "knowledge");
}

#[test]
fn a_bad_kind_names_folder_in_its_reason() {
    let text = BadResource::Kind(String::from("nope")).to_string();
    assert!(text.contains("folder"));
    assert!(text.contains("knowledge"));
}
