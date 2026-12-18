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
fn weave_kind_is_a_kind_the_store_reads_and_writes() {
    assert_eq!(Kind::named("weave"), Ok(Kind::Weave));
    assert_eq!(Kind::Weave.word(), "weave");
}

#[test]
fn a_bad_kind_names_folder_in_its_reason() {
    let text = BadResource::Kind(String::from("nope")).to_string();
    assert!(text.contains("folder"));
    assert!(text.contains("knowledge"));
}

#[test]
fn weave_kind_is_named_in_a_bad_kind_s_reason() {
    let text = BadResource::Kind(String::from("nope")).to_string();
    assert!(text.ends_with("knowledge, or weave"));
}

use rstest::rstest;
use thread_flow_domain::resource::{
    BODY_BYTES, ID_BYTES, NAME_BYTES, Source, check_body, check_id, check_name,
};

#[rstest]
#[case("a")]
#[case("assistant")]
#[case("a1-b2")]
fn res_id_a_lowercase_slug_is_taken(#[case] id: &str) {
    assert_eq!(check_id(id), Ok(()));
}

#[rstest]
#[case("")]
#[case("A")]
#[case("1a")]
#[case("-a")]
#[case("a-")]
#[case("a_b")]
#[case("a.b")]
#[case(" a")]
fn res_id_anything_else_is_refused(#[case] id: &str) {
    assert!(check_id(id).is_err());
}

#[test]
fn res_id_of_the_largest_size_is_taken_and_one_byte_more_is_refused() {
    assert_eq!(check_id(&"a".repeat(ID_BYTES)), Ok(()));
    assert!(check_id(&"a".repeat(ID_BYTES + 1)).is_err());
}

#[rstest]
#[case("A folder")]
#[case("  padded  ")]
#[case("日本語")]
fn res_name_a_name_is_taken(#[case] name: &str) {
    assert_eq!(check_name(name), Ok(()));
}

#[rstest]
#[case("")]
#[case("   ")]
#[case("a\nb")]
#[case("\u{7f}")]
fn res_name_anything_else_is_refused(#[case] name: &str) {
    assert!(check_name(name).is_err());
}

#[test]
fn res_name_of_the_largest_size_is_taken_and_one_byte_more_is_refused() {
    assert_eq!(check_name(&"n".repeat(NAME_BYTES)), Ok(()));
    assert!(check_name(&"n".repeat(NAME_BYTES + 1)).is_err());
}

#[rstest]
#[case("{}")]
#[case("[]")]
#[case("{\"a\":1}")]
fn res_body_json_is_taken(#[case] body: &str) {
    assert_eq!(check_body(body.as_bytes()), Ok(()));
}

#[test]
fn res_body_of_the_largest_size_is_taken_and_one_byte_more_is_refused() {
    let most = format!("[{}]", " ".repeat(BODY_BYTES - 2));
    let more = format!("[{}]", " ".repeat(BODY_BYTES - 1));
    assert_eq!(most.len(), BODY_BYTES);
    assert_eq!(check_body(most.as_bytes()), Ok(()));
    assert!(check_body(more.as_bytes()).is_err());
}

#[test]
fn res_body_that_is_empty_is_refused() {
    assert!(check_body(b"").is_err());
}

#[test]
fn res_source_is_builtin_or_user() {
    assert_eq!(Source::named("builtin"), Ok(Source::Builtin));
    assert_eq!(Source::named("user"), Ok(Source::User));
    assert_eq!(Source::Builtin.word(), "builtin");
    assert_eq!(Source::User.word(), "user");
    assert!(Source::named("mine").is_err());
}

/// A weave a run adds takes the id its name makes (`WEAVE-propose-apply`).
#[rstest]
#[case("The Loop", "the-loop")]
#[case("  2 shore weave!", "shore-weave")]
#[case("Café crème", "caf-cr-me")]
#[case("日本", "")]
fn an_id_is_made_from_a_name(#[case] name: &str, #[case] id: &str) {
    assert_eq!(thread_flow_domain::resource::id_from_name(name), id);
}

#[test]
fn an_id_made_from_a_long_name_is_at_most_the_longest_id() {
    let id = thread_flow_domain::resource::id_from_name(&"ab ".repeat(40));
    assert!(id.len() <= thread_flow_domain::resource::ID_BYTES);
    assert!(thread_flow_domain::resource::check_id(&id).is_ok());
}
