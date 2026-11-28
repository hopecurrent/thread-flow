// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The store port's defaults: a store that keeps no setting and no resource
//! says so, and changing one is not an error.

use std::io;

use thread_flow_domain::entry::Entry;
use thread_flow_domain::resource::Kind;
use thread_flow_ports::Store;

/// A store that keeps entries only, and takes every default the trait gives.
struct Bare;

impl Store for Bare {
    fn append(&mut self, _entry: &Entry) -> io::Result<()> {
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        Ok(Vec::new())
    }
}

#[test]
fn a_store_that_keeps_no_setting_answers_none() {
    assert!(Bare.setting("model-table").expect("it answers").is_none());
}

#[test]
fn changing_a_setting_on_a_store_that_keeps_none_is_not_an_error() {
    let mut store = Bare;
    assert!(store.keep_setting("model-table", b"[]").is_ok());
}

#[test]
fn a_store_that_keeps_no_resource_answers_none() {
    assert!(
        Bare.resource(Kind::Provider, "local")
            .expect("it answers")
            .is_none()
    );
}

#[test]
fn a_store_that_keeps_no_resource_answers_an_empty_list() {
    assert!(
        Bare.resources(Kind::Provider)
            .expect("it answers")
            .is_empty()
    );
}

#[test]
fn changing_a_resource_on_a_store_that_keeps_none_is_not_an_error() {
    let mut store = Bare;
    assert!(store.remove_resource(Kind::Provider, "local").is_ok());
}
