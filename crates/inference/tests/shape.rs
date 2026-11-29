// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The crate stands apart (`INF-apart`): no thread-flow crate, and no knowledge
//! of persistence.

/// Every source file's text, by its name under `src`.
const SOURCES: [(&str, &str); 12] = [
    ("call.rs", include_str!("../src/call.rs")),
    ("catalog.rs", include_str!("../src/catalog.rs")),
    ("failed.rs", include_str!("../src/failed.rs")),
    ("fake.rs", include_str!("../src/fake.rs")),
    ("lib.rs", include_str!("../src/lib.rs")),
    ("port.rs", include_str!("../src/port.rs")),
    ("profile.rs", include_str!("../src/profile.rs")),
    ("profiles/mod.rs", include_str!("../src/profiles/mod.rs")),
    ("wire/chat.rs", include_str!("../src/wire/chat.rs")),
    (
        "wire/decisions.rs",
        include_str!("../src/wire/decisions.rs"),
    ),
    ("wire/mod.rs", include_str!("../src/wire/mod.rs")),
    ("wire/recorded.rs", include_str!("../src/wire/recorded.rs")),
];

#[test]
fn inf_apart_the_crate_imports_no_thread_flow_crate_and_knows_no_persistence() {
    SOURCES.into_iter().for_each(|(name, source)| {
        assert!(
            !source.contains("thread_flow_"),
            "{name} imports a thread-flow crate"
        );
        assert!(!source.contains("persistence"), "{name} knows persistence");
    });
}
