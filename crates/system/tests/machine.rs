// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! This machine, as the part says it (`thread_flow_system::this_machine`;
//! `design/decisions/0027-this-machine-is-the-system-parts.md`, point 1;
//! `design/seams/system.md`, "This machine"). The same tests on every
//! system; a test of the part may name the system Rust says it runs on.

use thread_flow_system::{System, this_machine};

/// A system the workspace builds on is one the part names, by the name Rust
/// gives it.
#[test]
fn this_machine_is_a_system_the_part_names_by_rusts_name() {
    let system = this_machine().system();

    assert_eq!(system.map(System::name), Some(std::env::consts::OS));
}

/// Each system the part knows is named back from its own name.
#[test]
fn each_system_is_named_back_from_its_name() {
    let named: Vec<Option<System>> = System::ALL
        .iter()
        .map(|system| System::named(system.name()))
        .collect();

    assert_eq!(named, System::ALL.map(Some).to_vec());
}

/// A system the workspace does not build on is none of the part's.
#[test]
fn a_system_the_workspace_does_not_name_is_none() {
    assert_eq!(System::named("freebsd"), None);
}
